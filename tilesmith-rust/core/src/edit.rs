//! Reading and changing settings by key, like the panel inputs of today's app (data-k="<key>" and applyKey()): a
//! per-wall key reads and writes the selected wall, cw / ch the selected canvas, the rest the global settings.
//! Numbers are clamped to LIM; a few keys have follow-ups (a new tile model brings its figures, a new processor its
//! port capacity).
use crate::catalog::tables;
use crate::project::{num, Project};
use serde_json::{json, Value};

/// where a key lives
fn is_wall_key(k: &str) -> bool {
    tables().wall_keys().contains(&k)
}

impl Project {
    /// the current value of a setting
    pub fn get(&self, k: &str) -> Value {
        match k {
            "cw" => json!(self.canvas().cw),
            "ch" => json!(self.canvas().ch),
            _ if is_wall_key(k) => self.wall().get(k).cloned().unwrap_or(Value::Null),
            _ => self
                .s
                .get(k)
                .cloned()
                .or_else(|| tables().defaults().get(k).cloned())
                .unwrap_or(Value::Null),
        }
    }

    pub fn get_f(&self, k: &str) -> f64 {
        self.get(k).as_f64().unwrap_or(0.0)
    }

    pub fn get_s(&self, k: &str) -> String {
        match self.get(k) {
            Value::String(s) => s,
            Value::Null => String::new(),
            v => v.to_string(),
        }
    }

    pub fn get_b(&self, k: &str) -> bool {
        self.get(k).as_bool().unwrap_or(false)
    }

    fn put(&mut self, k: &str, v: Value) {
        match k {
            "cw" => self.canvas_mut().cw = v.as_f64().unwrap_or(1920.0) as i64,
            "ch" => self.canvas_mut().ch = v.as_f64().unwrap_or(1080.0) as i64,
            _ if is_wall_key(k) => {
                self.wall_mut().insert(k.into(), v);
            }
            _ => {
                self.s.insert(k.into(), v);
            }
        }
    }

    /// applyKey(): sets a setting from the text a control gives (a number, a checkbox "true" / "false", a choice or
    /// text). Returns false when the text is not a usable value (an empty or bad number), and nothing changes.
    pub fn set(&mut self, k: &str, text: &str) -> bool {
        let cur = self.get(k);
        let v = match &cur {
            Value::Bool(_) => json!(text == "true"),
            Value::Number(_) => {
                let Ok(mut f) = text.trim().parse::<f64>() else {
                    return false;
                };
                if !f.is_finite() {
                    return false;
                }
                if let Some((lo, hi)) = tables().limit(k) {
                    f = f.clamp(lo, hi);
                }
                if matches!(k, "cw" | "ch" | "cols" | "rows" | "tw" | "th" | "ox" | "oy") {
                    f = f.round();
                }
                num(f)
            }
            _ => json!(text),
        };
        self.set_value(k, v);
        true
    }

    /// sets a setting to a value and runs its follow-ups
    pub fn set_value(&mut self, k: &str, v: Value) {
        self.put(k, v);
        if k == "preset" {
            self.apply_preset();
        }
        if matches!(k, "proc" | "fps" | "bpc" | "ull") {
            self.apply_spec();
        }
    }

    /// applyPreset(): a built-in tile model brings its own figures
    pub fn apply_preset(&mut self) {
        let p = self.get_s("preset");
        if let Some(m) = tables().model(&p) {
            for (k, v) in [
                ("wmm", m.wmm),
                ("hmm", m.hmm),
                ("tw", m.pxw),
                ("th", m.pxh),
                ("pitch", m.pitch),
                ("kg", m.kg),
                ("wmax", m.wmax),
                ("dmm", m.dmm),
            ] {
                self.wall_mut().insert(k.into(), num(v));
            }
        }
    }

    /// applySpec(): the pixels per port and ports of the chosen processor
    pub fn apply_spec(&mut self) {
        let name = self.get_s("proc");
        let Some(m) = tables()
            .get("PROC")
            .get(&name)
            .and_then(|v| v.as_object())
            .cloned()
        else {
            return;
        };
        let px = spec_px(&m, self.get_f("bpc"), self.get_f("fps"), self.get_b("ull"));
        self.s.insert("ppx".into(), json!(px));
        if let Some(p) = m.get("ports") {
            self.s.insert("pports".into(), p.clone());
        }
    }
}

/// specPx(): pixels one output port of processor m can drive at the frame rate and bit depth. Each maker scales
/// differently: a published table, Brompton (halves at 10 bit, halves again with ultra-low latency), NovaStar (its
/// 10-bit figure), fixed or linear in bit depth.
pub fn spec_px(m: &serde_json::Map<String, Value>, bpc: f64, fps: f64, ull: bool) -> i64 {
    let f = |k: &str| m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    if f("px") == 0.0 {
        return 0;
    }
    let sc = m.get("sc").and_then(|v| v.as_str()).unwrap_or("");
    if sc == "table" {
        return tab_px(
            m.get("tab").and_then(|v| v.as_str()).unwrap_or(""),
            bpc,
            fps,
        );
    }
    let mut v = f("px") * f("hz") / fps;
    match sc {
        "brompton" => {
            v *= 8.0 / bpc;
            if ull {
                v /= 2.0;
            }
        }
        "novastar" => {
            if bpc > 8.0 {
                v = if f("px10") > 0.0 {
                    f("px10") * f("hz") / fps
                } else {
                    v / 2.0
                };
            }
        }
        "fixed" => {
            if bpc > f("bpc") {
                v *= f("bpc") / bpc;
            }
        }
        _ => v *= f("bpc") / bpc,
    }
    v.floor() as i64
}

/// tabPx(): pixels per port from a processor's published table for the nearest bit depth at or above bpc and the
/// nearest frame rate at or above fps (no published capacity above the last row: 0)
fn tab_px(name: &str, bpc: f64, fps: f64) -> i64 {
    let Some(t) = tables().get("PTAB").get(name).and_then(|v| v.as_object()) else {
        return 0;
    };
    let mut ds: Vec<f64> = t.keys().filter_map(|k| k.parse().ok()).collect();
    ds.sort_by(|a, b| a.total_cmp(b));
    let Some(d) = ds.iter().find(|&&x| x >= bpc).or(ds.last()) else {
        return 0;
    };
    let Some(row) = t.get(&format!("{d}")).and_then(|v| v.as_object()) else {
        return 0;
    };
    let mut rs: Vec<f64> = row.keys().filter_map(|k| k.parse().ok()).collect();
    rs.sort_by(|a, b| a.total_cmp(b));
    match rs.iter().find(|&&x| x >= fps - 1e-9) {
        Some(r) => row
            .get(&format!("{r}"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_to_the_right_place() {
        let mut p = Project::default();
        assert!(p.set("cols", "9.4"));
        assert_eq!(p.wall()["cols"], json!(9));
        assert!(p.set("cols", "500"));
        assert_eq!(p.get("cols"), json!(64));
        assert!(!p.set("rows", "abc"));
        assert!(p.set("cw", "3840"));
        assert_eq!(p.canvas().cw, 3840);
        assert!(p.set("ids", "false"));
        assert_eq!(p.s["ids"], json!(false));
        assert!(p.set("proc", "Brompton Tessera S4"));
        assert_eq!(p.s["ppx"], json!(525000));
        assert_eq!(p.s["pports"], json!(4));
        p.set("bpc", "10");
        assert_eq!(p.s["ppx"], json!(420000));
    }
}
