//! The panel's buttons that change the design: canvases (add, duplicate, remove, select, size presets, fit to the
//! walls), LED walls (add, duplicate, remove, select, arrangements, alignment), removed tiles and the next test
//! pattern. Ported from cvAdd(), cvDel(), addWall(), wallOwn(), delWall(), fitCanvas(), the al / arr / res actions,
//! restoreAll() and nextPattern() in index.html.
use crate::catalog::tables;
use crate::eng::{pieces, W};
use crate::project::{wall_default, Canvas, Project};
use serde_json::{json, Map, Value};

/// gap kept between walls placed side by side (GAP)
pub const GAP: i64 = 2;

/// canvas size presets (R)
pub const RES: [(&str, i64, i64); 6] = [
    ("1080p Full HD", 1920, 1080),
    ("4K UHD", 3840, 2160),
    ("2K DCI", 2048, 1080),
    ("4K DCI", 4096, 2160),
    ("720p HD", 1280, 720),
    ("32:9 Banner", 3840, 1080),
];

/// wW / wH: a wall's size in pixels
pub fn wall_size(m: &Map<String, Value>) -> (i64, i64) {
    let p = pieces(&W::of(m));
    (p.bw, p.bh)
}

fn ni(m: &Map<String, Value>, k: &str) -> i64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64
}

fn strs(k: &str) -> Vec<String> {
    tables()
        .get(k)
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

impl Project {
    /// selWall(): select wall i of the current canvas
    pub fn select_wall(&mut self, i: usize) {
        let c = self.canvas_mut();
        if i < c.walls.len() {
            c.cur = i;
        }
    }

    /// select canvas i
    pub fn select_canvas(&mut self, i: usize) {
        if i < self.cvs.len() {
            self.ac = i;
        }
    }

    /// addWall(copy): a new wall gets a small grid, its own pattern and colour and no wiring; a copy keeps everything.
    /// It goes right of or below the existing walls when it fits on the canvas.
    pub fn add_wall(&mut self, copy: bool) {
        let c = self.canvas();
        let b = c.walls[c.cur].clone();
        let mut w = b.clone();
        // wallOwn(): power wiring is the wall's own
        w.insert("pown".into(), json!(true));
        if !copy {
            w.insert("wman".into(), json!([]));
            w.insert("pman".into(), json!([]));
            w.insert("pmode".into(), json!("None"));
            w.insert("pcabs".into(), json!(0));
            w.insert("glk".into(), json!([]));
            w.insert("cols".into(), json!(4));
            w.insert("rows".into(), json!(3));
            w.insert("patImg".into(), Value::Null);
            w.insert("corner".into(), json!("Top-left"));
            w.insert("dir".into(), json!("Horizontal"));
            w.insert("bmode".into(), json!("Ground stack"));
            let used: Vec<&str> = c
                .walls
                .iter()
                .filter_map(|x| x.get("pat").and_then(|v| v.as_str()))
                .collect();
            let pat = strs("PATS")
                .into_iter()
                .find(|q| !used.contains(&q.as_str()))
                .unwrap_or_else(|| "tileshade".into());
            w.insert("pat".into(), json!(pat));
            let sh = strs("SHADES");
            w.insert("shadeC".into(), json!(sh[c.walls.len() % sh.len().max(1)]));
            w.insert("name".into(), json!(format!("Wall {}", c.walls.len() + 1)));
            // a new grid has no removed tiles or half-tile layout
            w.insert("gone".into(), json!([]));
            w.insert("half".into(), json!([]));
            w.insert("lay".into(), json!({}));
        } else {
            let n = b
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Wall");
            w.insert("name".into(), json!(format!("{n} copy")));
        }
        let (ww, wh) = wall_size(&w);
        let r = c
            .walls
            .iter()
            .map(|x| ni(x, "ox") + wall_size(x).0)
            .max()
            .unwrap_or(0);
        let bm = c
            .walls
            .iter()
            .map(|x| ni(x, "oy") + wall_size(x).1)
            .max()
            .unwrap_or(0);
        let (cw, ch) = (c.cw, c.ch);
        let (ox, oy) = if r + GAP + ww <= cw {
            (r + GAP, ni(&b, "oy"))
        } else if r + ww <= cw {
            (r, ni(&b, "oy"))
        } else if bm + GAP + wh <= ch {
            (0, bm + GAP)
        } else if bm + wh <= ch {
            (0, bm)
        } else {
            (ni(&b, "ox") + 40, ni(&b, "oy") + 40)
        };
        w.insert("ox".into(), json!(ox));
        w.insert("oy".into(), json!(oy));
        let c = self.canvas_mut();
        c.walls.push(w);
        c.cur = c.walls.len() - 1;
    }

    /// delWall(): removes the selected wall (never the last one)
    pub fn del_wall(&mut self) {
        let c = self.canvas_mut();
        if c.walls.len() < 2 {
            return;
        }
        c.walls.remove(c.cur);
        c.cur = c.cur.min(c.walls.len() - 1);
    }

    /// fitCanvas(): moves the walls so none is left of or above the canvas, then sizes the canvas to just hold them
    pub fn fit_canvas(&mut self) {
        let c = self.canvas_mut();
        let mx = c
            .walls
            .iter()
            .map(|w| ni(w, "ox"))
            .min()
            .unwrap_or(0)
            .min(0);
        let my = c
            .walls
            .iter()
            .map(|w| ni(w, "oy"))
            .min()
            .unwrap_or(0)
            .min(0);
        for w in &mut c.walls {
            let (x, y) = (ni(w, "ox") - mx, ni(w, "oy") - my);
            w.insert("ox".into(), json!(x));
            w.insert("oy".into(), json!(y));
        }
        c.cw = c
            .walls
            .iter()
            .map(|w| ni(w, "ox") + wall_size(w).0)
            .max()
            .unwrap_or(1920)
            .clamp(16, 8192);
        c.ch = c
            .walls
            .iter()
            .map(|w| ni(w, "oy") + wall_size(w).1)
            .max()
            .unwrap_or(1080)
            .clamp(16, 8192);
    }

    /// the al action: put the selected wall at the top-left, centre, top-centre, bottom-left or bottom-centre
    pub fn align(&mut self, v: &str) {
        let (cw, ch) = (self.canvas().cw, self.canvas().ch);
        let (ww, wh) = wall_size(self.wall());
        let x = if v.starts_with('c') || v == "tc" || v == "bc" {
            ((cw - ww) as f64 / 2.0).round() as i64
        } else {
            0
        };
        let y = if v == "c" {
            ((ch - wh) as f64 / 2.0).round() as i64
        } else if v.starts_with('b') {
            ch - wh
        } else {
            0
        };
        let w = self.wall_mut();
        w.insert(
            "ox".into(),
            json!(if v == "tl" || v == "bl" { 0 } else { x }),
        );
        w.insert("oy".into(), json!(y));
    }

    /// the arr action: a grid of "colsxrows" tiles
    pub fn arrange(&mut self, v: &str) {
        let mut it = v.split('x').filter_map(|s| s.parse::<i64>().ok());
        if let (Some(c), Some(r)) = (it.next(), it.next()) {
            let w = self.wall_mut();
            w.insert("cols".into(), json!(c));
            w.insert("rows".into(), json!(r));
        }
    }

    /// the res action: a canvas size preset
    pub fn res(&mut self, name: &str) {
        if let Some(&(_, w, h)) = RES.iter().find(|r| r.0 == name) {
            let c = self.canvas_mut();
            c.cw = w;
            c.ch = h;
        }
    }

    /// cvAdd(dup): a new canvas (1920 x 1080 with one default wall) or a copy of the selected one, then selected
    pub fn add_canvas(&mut self, dup: bool) {
        let src = self.canvas().clone();
        let used: Vec<String> = self.cvs.iter().map(|c| c.name.clone()).collect();
        let mut n = self.cvs.len() + 1;
        while used.contains(&format!("Canvas {n}")) {
            n += 1;
        }
        let mut name = if dup {
            format!("{} copy", src.name)
        } else {
            format!("Canvas {n}")
        };
        while dup && used.contains(&name) {
            name += " copy";
        }
        let c = if dup {
            Canvas { name, ..src }
        } else {
            Canvas {
                name,
                cw: 1920,
                ch: 1080,
                walls: vec![wall_default()],
                cur: 0,
            }
        };
        self.cvs.push(c);
        self.ac = self.cvs.len() - 1;
    }

    /// cvDel(): removes the selected canvas (never the last one)
    pub fn del_canvas(&mut self) {
        if self.cvs.len() < 2 {
            return;
        }
        self.cvs.remove(self.ac);
        self.ac = self.ac.min(self.cvs.len() - 1);
    }

    /// restoreAll(): puts every removed tile of a plain grid back
    pub fn restore_tiles(&mut self) {
        self.wall_mut().insert("gone".into(), json!([]));
    }

    /// nextPattern(): the next test pattern in the list (custom only when the wall has its own picture)
    pub fn next_pattern(&mut self) -> String {
        let list = tables().patterns();
        let cur = self.get_s("pat");
        let has_img = self.wall().get("patImg").is_some_and(|v| v.is_string());
        let mut i = list.iter().position(|p| *p == cur).unwrap_or(0);
        for _ in 0..list.len() {
            i = (i + 1) % list.len();
            if list[i] != "custom" || has_img {
                break;
            }
        }
        let n = list[i].to_string();
        self.wall_mut().insert("pat".into(), json!(n));
        n
    }

    /// moves the selected wall to x, y (dragging in the viewport)
    pub fn move_wall(&mut self, i: usize, x: i64, y: i64) {
        if let Some(w) = self.canvas_mut().walls.get_mut(i) {
            w.insert("ox".into(), json!(x.clamp(-20000, 20000)));
            w.insert("oy".into(), json!(y.clamp(-20000, 20000)));
        }
    }

    /// takes tile (c, r) of a plain grid out, or puts it back (Remove tiles in the viewport)
    pub fn toggle_gone(&mut self, c: i64, r: i64, out: bool) {
        let w = self.wall_mut();
        let cols = ni(w, "cols");
        let rows = ni(w, "rows");
        if c < 0 || r < 0 || c >= cols || r >= rows {
            return;
        }
        // removed tiles are saved as [column, row] pairs
        let mut g: Vec<(i64, i64)> = w
            .get("gone")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| Some((x.get(0)?.as_f64()? as i64, x.get(1)?.as_f64()? as i64)))
                    .filter(|&(x, y)| x >= 0 && y >= 0 && x < cols && y < rows)
                    .collect()
            })
            .unwrap_or_default();
        let has = g.contains(&(c, r));
        if out && !has {
            // never the last tile
            if (g.len() as i64) + 1 >= cols * rows {
                return;
            }
            g.push((c, r));
        } else if !out && has {
            g.retain(|&x| x != (c, r));
        }
        let g: Vec<[i64; 2]> = g.into_iter().map(|(a, b)| [a, b]).collect();
        w.insert("gone".into(), json!(g));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_and_canvases() {
        let mut p = Project::default();
        p.add_wall(false);
        assert_eq!(p.canvas().walls.len(), 2);
        assert_eq!(p.canvas().cur, 1);
        // the default wall is 1152 px wide; with the 2 px gap a 768 px wall would not fit, so it goes right beside it
        assert_eq!(p.wall()["ox"], json!(1152));
        assert_eq!(p.wall()["pat"], json!("SMPTEbars"));
        p.add_wall(true);
        assert_eq!(p.wall()["name"], json!("Wall 2 copy"));
        p.del_wall();
        assert_eq!(p.canvas().walls.len(), 2);
        p.align("c");
        p.fit_canvas();
        p.add_canvas(true);
        assert_eq!(p.cvs.len(), 2);
        assert_eq!(p.canvas().name, "Canvas 1 copy");
        p.del_canvas();
        assert_eq!(p.cvs.len(), 1);
        p.toggle_gone(1, 1, true);
        assert_eq!(p.wall()["gone"], json!([[1, 1]]));
        assert_eq!(p.next_pattern(), "ramp");
    }
}
