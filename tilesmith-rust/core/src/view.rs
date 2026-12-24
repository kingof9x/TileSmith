//! What the mouse does in the viewport: finding the wall under it, dragging a wall with snapping (and pushing it
//! clear of other walls afterwards), removing tiles and drawing data and power paths by hand. Ported from hitWall(),
//! snapPos(), keepGap(), pieceAt(), goneDrag(), wireDrag(), manAdd(), pmanAdd() and manWired() in index.html.
use crate::actions::{wall_size, GAP};
use crate::eng::{pieces, Pieces, W};
use crate::power::{pw_c, tpc_w};
use crate::project::Project;
use crate::wiring::{man_chains, tpp, El};
use serde_json::{json, Map, Value};

fn ni(m: &Map<String, Value>, k: &str) -> i64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64
}

/// a drag across tiles (removing tiles or hand wiring): the last point and tile, and whether it takes tiles out
#[derive(Default)]
pub struct TileDrag {
    pub(crate) last: Option<(f64, f64)>,
    pub(crate) tile: Option<String>,
    brush: bool,
    /// half-tile layouts: what the press does, repeated along the drag
    pub(crate) act: Option<crate::half::Act>,
}

thread_local! {
    /// pcSel: the hand-drawn power circuit a chip picked to draw onto (None = the last one)
    pub static PC_SEL: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// pcIdx(): the circuit of wall m that tiles drawn now go onto (index into pman)
pub fn pc_idx(m: &Map<String, Value>) -> Option<usize> {
    let n = m
        .get("pman")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    match PC_SEL.with(|c| c.get()) {
        Some(i) if i < n => Some(i),
        _ => n.checked_sub(1),
    }
}

/// guide lines to draw while a wall snaps: x of a vertical line, y of a horizontal one (canvas pixels)
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Guides {
    pub v: Option<f64>,
    pub h: Option<f64>,
}

/// pieceAt(): the tile of wall m at wall pixel x, y (its wiring entry and its list index)
pub fn piece_at(m: &Map<String, Value>, pc: &Pieces, x: f64, y: f64) -> Option<(El, usize)> {
    if x < 0.0 || y < 0.0 || x >= pc.bw as f64 || y >= pc.bh as f64 {
        return None;
    }
    if pc.lay {
        let g = pc.g.as_ref()?;
        let k = ((y + pc.y0 as f64) / g.uh as f64).floor() as i64 * g.uc
            + ((x + pc.x0 as f64) / g.uw as f64).floor() as i64;
        let i = *pc.um.get(&k)?;
        let p = &pc.list[i];
        return Some(((p.u, p.v), i));
    }
    let (tw, th) = (ni(m, "tw").max(1) as f64, ni(m, "th").max(1) as f64);
    let e = ((x / tw).floor() as i64, (y / th).floor() as i64);
    pc.by.get(&e).map(|&i| (e, i))
}

/// a wiring entry as saved: [c, r] on a plain grid, "u,v" on a half-tile layout
fn el_json(e: El, lay: bool) -> Value {
    if lay {
        json!(format!("{},{}", e.0, e.1))
    } else {
        json!([e.0, e.1])
    }
}

fn el_key(v: &Value) -> Option<El> {
    match v {
        Value::Array(a) => Some((a.first()?.as_f64()? as i64, a.get(1)?.as_f64()? as i64)),
        Value::String(s) => {
            let (a, b) = s.split_once(',')?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        }
        _ => None,
    }
}

/// the points every quarter tile between the last drag point and this one, so a fast drag misses no tile
fn steps(d: &TileDrag, m: &Map<String, Value>, x: f64, y: f64) -> Vec<(f64, f64)> {
    let (x0, y0) = d.last.unwrap_or((x, y));
    let q = (ni(m, "tw").min(ni(m, "th")).max(1) as f64) / 4.0;
    let n = (((x - x0).hypot(y - y0)) / q).ceil().max(1.0) as usize;
    (1..=n)
        .map(|k| {
            (
                x0 + (x - x0) * k as f64 / n as f64,
                y0 + (y - y0) * k as f64 / n as f64,
            )
        })
        .collect()
}

impl Project {
    /// pcToManual(): a wall with an automatic power pattern gets its circuits as hand-drawn ones to draw on
    pub fn pc_to_manual(&mut self) {
        if self.wall().get("pmode").and_then(|v| v.as_str()) == Some("Manual") {
            return;
        }
        let c = self.canvas();
        let pl = crate::power::power_plan(&self.s, &c.walls, self.ac);
        let lay = pieces(&W::of(self.wall())).lay;
        let man: Vec<Value> = pl
            .walls
            .get(c.cur)
            .map(|v| {
                v.iter()
                    .map(|x| Value::Array(x.tiles.iter().map(|e| el_json(*e, lay)).collect()))
                    .collect()
            })
            .unwrap_or_default();
        let w = self.wall_mut();
        w.insert("pman".into(), Value::Array(man));
        w.insert("pmode".into(), json!("Manual"));
    }

    /// hitWall(): the wall under canvas point x, y (topmost first)
    pub fn hit_wall(&self, x: f64, y: f64) -> Option<usize> {
        let c = self.canvas();
        c.walls.iter().enumerate().rev().find_map(|(i, w)| {
            let (ww, wh) = wall_size(w);
            let (ox, oy) = (ni(w, "ox") as f64, ni(w, "oy") as f64);
            (x >= ox && y >= oy && x < ox + ww as f64 && y < oy + wh as f64).then_some(i)
        })
    }

    /// snapPos(): where wall i lands when dragged to x, y with the view at zoom z: within 10 screen pixels it snaps to
    /// the canvas edges, to other walls' edges, and beside other walls with a GAP px gap
    pub fn snap_pos(&self, i: usize, x: f64, y: f64, z: f64) -> (i64, i64, Guides) {
        let c = self.canvas();
        let (ww, wh) = wall_size(&c.walls[i]);
        let (ww, wh) = (ww as f64, wh as f64);
        let t = (10.0 / z).max(1.0);
        let (mut bx, mut by, mut dx, mut dy) = (x, y, t + 0.001, t + 0.001);
        let mut g = Guides::default();
        let mut tx = |cand: f64, line: f64| {
            let d = (cand - x).abs();
            if d < dx {
                dx = d;
                bx = cand;
                g.v = Some(line);
            }
        };
        let (cw, ch) = (c.cw as f64, c.ch as f64);
        let gap = GAP as f64;
        tx(0.0, 0.0);
        tx(cw - ww, cw);
        let others: Vec<(f64, f64, f64, f64)> = c
            .walls
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, o)| {
                let (ow, oh) = wall_size(o);
                let (l, tp) = (ni(o, "ox") as f64, ni(o, "oy") as f64);
                (l, l + ow as f64, tp, tp + oh as f64)
            })
            .collect();
        for &(l, r, tp, b) in &others {
            if y < b + t && y + wh > tp - t {
                tx(r + gap, r + gap / 2.0);
                tx(l - gap - ww, l - gap / 2.0);
            }
            tx(l, l);
            tx(r - ww, r);
        }
        let mut ty = |cand: f64, line: f64| {
            let d = (cand - y).abs();
            if d < dy {
                dy = d;
                by = cand;
                g.h = Some(line);
            }
        };
        ty(0.0, 0.0);
        ty(ch - wh, ch);
        for &(l, r, tp, b) in &others {
            if x < r + t && x + ww > l - t {
                ty(b + gap, b + gap / 2.0);
                ty(tp - gap - wh, tp - gap / 2.0);
            }
            ty(tp, tp);
            ty(b - wh, b);
        }
        (bx.round() as i64, by.round() as i64, g)
    }

    /// keepGap(): after a drag, pushes wall i out of any wall it overlaps or sits closer than GAP px to, preferring
    /// the smallest move that keeps it on the canvas
    pub fn keep_gap(&mut self, i: usize) {
        for _ in 0..12 {
            let c = self.canvas();
            let w = &c.walls[i];
            let (ww, wh) = wall_size(w);
            let (x, y) = (ni(w, "ox"), ni(w, "oy"));
            let hit = c.walls.iter().enumerate().find_map(|(j, o)| {
                let (ow, oh) = wall_size(o);
                let (ox, oy) = (ni(o, "ox"), ni(o, "oy"));
                (j != i
                    && x < ox + ow + GAP
                    && ox < x + ww + GAP
                    && y < oy + oh + GAP
                    && oy < y + wh + GAP)
                    .then_some((ox, oy, ow, oh))
            });
            let Some((ox, oy, ow, oh)) = hit else { break };
            let (cw, ch) = (c.cw, c.ch);
            let mut moves: Vec<((i64, i64), i64)> = [
                (ox - GAP - ww - x, 0),
                (ox + ow + GAP - x, 0),
                (0, oy - GAP - wh - y),
                (0, oy + oh + GAP - y),
            ]
            .into_iter()
            .map(|m| {
                (
                    m,
                    i64::from(x + m.0 < 0 || y + m.1 < 0 || x + m.0 + ww > cw || y + m.1 + wh > ch),
                )
            })
            .collect();
            // JS sorts by |dx + dy| (one of them is always 0)
            moves.sort_by_key(|(m, off)| (*off, (m.0 + m.1).abs()));
            let m = moves[0].0;
            self.move_wall(i, x + m.0, y + m.1);
        }
    }

    /// goneDrag(): Remove tiles: the first tile pressed decides whether the drag takes tiles out or puts them back.
    /// x, y are canvas pixels. Returns whether anything changed. On a half-tile layout a press on a tile takes the whole tile out.
    pub fn gone_drag(&mut self, d: &mut TileDrag, x: f64, y: f64, down: bool) -> bool {
        let w = self.wall().clone();
        let pc = pieces(&W::of(&w));
        if pc.lay {
            return self.gone_drag_lay(d, x, y, down);
        }
        let (ox, oy, tw, th) = (
            ni(&w, "ox") as f64,
            ni(&w, "oy") as f64,
            ni(&w, "tw").max(1) as f64,
            ni(&w, "th").max(1) as f64,
        );
        let (cols, rows) = (ni(&w, "cols"), ni(&w, "rows"));
        let mut first = down;
        let mut ch = false;
        for (px, py) in steps(d, &w, x, y) {
            let (c, r) = (
                ((px - ox) / tw).floor() as i64,
                ((py - oy) / th).floor() as i64,
            );
            if c < 0 || r < 0 || c >= cols || r >= rows {
                continue;
            }
            let key = format!("{c},{r}");
            if d.tile.as_deref() == Some(&key) {
                continue;
            }
            d.tile = Some(key);
            if first {
                d.brush = pc.by.contains_key(&(c, r));
                first = false;
            }
            self.toggle_gone(c, r, d.brush);
            ch = true;
        }
        d.last = Some((x, y));
        ch
    }

    /// wireDrag(): hand wiring: tiles pressed or crossed join the current port (power: circuit) in order; dragging back
    /// over the previous tile takes the last one off. Returns whether anything changed, and a message when a tile
    /// cannot be added.
    pub fn wire_drag(
        &mut self,
        d: &mut TileDrag,
        x: f64,
        y: f64,
        down: bool,
        power: bool,
    ) -> (bool, Option<String>) {
        let w = self.wall().clone();
        let pc = pieces(&W::of(&w));
        let (ox, oy, tw, th) = (
            ni(&w, "ox") as f64,
            ni(&w, "oy") as f64,
            ni(&w, "tw").max(1) as f64,
            ni(&w, "th").max(1) as f64,
        );
        let (cols, rows) = (ni(&w, "cols"), ni(&w, "rows"));
        let mut how = if down { "down" } else { "move" };
        let (mut ch, mut msg) = (false, None);
        for (px, py) in steps(d, &w, x, y) {
            let (c, r) = (
                ((px - ox) / tw).floor() as i64,
                ((py - oy) / th).floor() as i64,
            );
            if c < 0 || r < 0 || c >= cols || r >= rows {
                continue;
            }
            let hit = piece_at(&w, &pc, px - ox, py - oy);
            let key = match hit {
                Some((e, _)) => format!("{},{}", e.0, e.1),
                None => format!("none:{c},{r}"),
            };
            if d.tile.as_deref() == Some(&key) {
                continue;
            }
            d.tile = Some(key);
            let m = self.man_add(hit, how, power);
            if m.is_some() || how == "down" {
                msg = m;
            }
            how = "move";
            ch = true;
        }
        d.last = Some((x, y));
        (ch, msg)
    }

    /// manAdd() / pmanAdd(): adds a tile to the path being drawn, or says why not
    fn man_add(&mut self, hit: Option<(El, usize)>, how: &str, power: bool) -> Option<String> {
        let s = self.s.clone();
        let w = self.wall().clone();
        let wl = W::of(&w);
        let pc = pieces(&wl);
        let key = if power { "pman" } else { "wman" };
        let mut m: Vec<Value> = w
            .get(key)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let Some((e, i)) = hit else {
            return (how != "move").then(|| "There is no tile there.".into());
        };
        let put = |p: &mut Project, m: Vec<Value>| {
            p.wall_mut().insert(key.into(), Value::Array(m));
        };
        // power: the circuit a chip picked, else the last
        let at = if power {
            pc_idx(&w).unwrap_or(0)
        } else {
            m.len().saturating_sub(1)
        };
        if man_chains(&w, &pc, key).iter().any(|ch| ch.contains(&e)) {
            // manWired(): passing over the previous tile while dragging takes the last one off
            let l = m.get_mut(at).and_then(|l| l.as_array_mut());
            let (last, prev) = match &l {
                Some(l) => (
                    l.last().and_then(el_key),
                    l.len().checked_sub(2).and_then(|k| el_key(&l[k])),
                ),
                None => (None, None),
            };
            if how == "move" {
                if prev == Some(e) {
                    if let Some(l) = l {
                        l.pop();
                    }
                    put(self, m);
                }
                return None;
            }
            return (last != Some(e)).then(|| {
                if power {
                    "That tile already has power."
                } else {
                    "That tile is already wired."
                }
                .into()
            });
        }
        let t = if power { tpc_w(&s, &w) } else { tpp(&s, &wl) };
        if t < 1 {
            return Some(
                if power {
                    "One tile draws more than a circuit can supply at these settings."
                } else {
                    "One tile has more pixels than a port can drive at these settings."
                }
                .into(),
            );
        }
        if m.is_empty() {
            m.push(json!([]));
        }
        let at = at.min(m.len() - 1);
        let last: Vec<El> = m
            .get(at)
            .and_then(|l| l.as_array())
            .map(|l| l.iter().filter_map(el_key).collect())
            .unwrap_or_default();
        let p = &pc.list[i];
        if pc.lay || pc.nh > 0 {
            if power {
                let cw = pw_c(&s, &w).cw;
                let plink = ni(&w, "plink");
                let sum: f64 = last
                    .iter()
                    .filter_map(|q| pc.of(*q))
                    .map(|x| x.watts)
                    .sum::<f64>()
                    + p.watts;
                if sum > cw + 1e-6 || (plink > 0 && last.len() as i64 >= plink) {
                    let lim = if plink > 0 {
                        format!(" or {plink} tiles")
                    } else {
                        String::new()
                    };
                    return Some(format!("This circuit is full ({} W{lim}). Click New circuit to start the next one.", crate::fmt::sep(cw.round() as i64)));
                }
            } else {
                let ppx = s.get("ppx").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let sum: i64 = last
                    .iter()
                    .filter_map(|q| pc.of(*q))
                    .map(|x| x.w * x.h)
                    .sum::<i64>()
                    + p.w * p.h;
                if sum as f64 > ppx {
                    return Some(format!(
                        "This port is full ({} px). Click New port to start the next one.",
                        crate::fmt::sep(ppx as i64)
                    ));
                }
            }
        } else if last.len() as i64 >= t {
            return Some(if power {
                format!(
                    "This circuit is full ({t} tiles). Click New circuit to start the next one."
                )
            } else {
                format!("This port is full ({t} tiles). Click New port to start the next one.")
            });
        }
        if let Some(l) = m.get_mut(at).and_then(|l| l.as_array_mut()) {
            l.push(el_json(e, pc.lay));
        }
        put(self, m);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_snap_and_wire() {
        let mut p = Project::default();
        // the default wall is 1152 x 768 on a 1920 x 1080 canvas
        assert_eq!(p.hit_wall(10.0, 10.0), Some(0));
        assert_eq!(p.hit_wall(1500.0, 10.0), None);
        // near the right edge it snaps flush to it
        let (x, y, g) = p.snap_pos(0, 1920.0 - 1152.0 - 4.0, 3.0, 1.0);
        assert_eq!((x, y), (768, 0));
        assert_eq!(
            g,
            Guides {
                v: Some(1920.0),
                h: Some(0.0)
            }
        );
        // a second wall dropped over the first is pushed clear with a 2 px gap
        p.add_wall(false);
        p.res("4K UHD");
        p.move_wall(1, 100, 0);
        p.keep_gap(1);
        // the smallest move that stays on the canvas: down below it
        assert_eq!(
            (p.wall()["ox"].clone(), p.wall()["oy"].clone()),
            (json!(100), json!(770))
        );
        // removing tiles: press on a tile, drag across the row
        p.select_wall(0);
        let mut d = TileDrag::default();
        assert!(p.gone_drag(&mut d, 10.0, 10.0, true));
        p.gone_drag(&mut d, 400.0, 10.0, false);
        assert_eq!(p.wall()["gone"], json!([[0, 0], [1, 0], [2, 0]]));
        // hand wiring needs a processor first
        let mut d = TileDrag::default();
        let (_, m) = p.wire_drag(&mut d, 300.0, 300.0, true, false);
        assert!(m.unwrap().starts_with("One tile has more pixels"));
        p.set("proc", "Brompton Tessera S4");
        let mut d = TileDrag::default();
        p.wire_drag(&mut d, 10.0, 200.0, true, false);
        p.wire_drag(&mut d, 400.0, 200.0, false, false);
        assert_eq!(p.wall()["wman"], json!([[[0, 1], [1, 1], [2, 1]]]));
        // dragging back over the previous tile takes the last one off
        p.wire_drag(&mut d, 250.0, 200.0, false, false);
        assert_eq!(p.wall()["wman"], json!([[[0, 1], [1, 1]]]));
    }
}
