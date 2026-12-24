//! A whole design: global settings, canvases and their LED walls. Opens and saves .tilesmith project files in the
//! same JSON layout as today's app (stateObj / applyState / applyCore in index.html).
//!
//! In the web app the settings object S holds the global settings AND a mirror of the selected wall. Here the walls
//! are always the source of truth and `s` holds only the global keys; `to_json()` puts the selected wall's keys back
//! into S when saving, so the file is the same.
use crate::catalog::tables;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub name: String,
    pub cw: i64,
    pub ch: i64,
    pub walls: Vec<Map<String, Value>>,
    pub cur: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    /// global settings (keys of S_DEF that are not per-wall keys)
    pub s: Map<String, Value>,
    pub cvs: Vec<Canvas>,
    /// the selected canvas
    pub ac: usize,
    /// parts of the file this version does not edit yet (crew, logo, DVD picture, user tiles, receiving cards), kept
    /// exactly as they were and written back on save
    pub keep: Map<String, Value>,
}

const SKIP: [&str; 3] = ["patImg", "boxImg", "play"];
const KEEP: [&str; 5] = ["crew", "logo", "dvd", "ut", "rc"];

fn same_type(a: &Value, b: &Value) -> bool {
    matches!(
        (a, b),
        (Value::Null, Value::Null)
            | (Value::Bool(_), Value::Bool(_))
            | (Value::Number(_), Value::Number(_))
            | (Value::String(_), Value::String(_))
            | (Value::Array(_), Value::Array(_))
            | (Value::Object(_), Value::Object(_))
    )
}

/// a JSON number, written as a whole number when it is one (like JavaScript)
pub fn num(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9e15 {
        json!(f as i64)
    } else {
        json!(f)
    }
}

/// a number clamped to the key's limits, or None when it is not a finite number
fn clamp(k: &str, v: &Value) -> Option<Value> {
    let f = v.as_f64()?;
    if !f.is_finite() {
        return None;
    }
    match tables().limit(k) {
        Some((lo, hi)) if f < lo || f > hi => Some(num(f.clamp(lo, hi))),
        _ => Some(v.clone()),
    }
}

/// a fresh wall: every per-wall key at its default (wallDef)
pub fn wall_default() -> Map<String, Value> {
    let t = tables();
    let d = t.defaults();
    let mut w = Map::new();
    for k in t.wall_keys() {
        w.insert(
            k.into(),
            if k == "patImg" || k == "boxImg" {
                Value::Null
            } else {
                d.get(k).cloned().unwrap_or(Value::Null)
            },
        );
    }
    w
}

fn global_default() -> Map<String, Value> {
    let t = tables();
    let wk = t.wall_keys();
    t.defaults()
        .iter()
        .filter(|(k, _)| !wk.contains(&k.as_str()) && !SKIP.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// reads one wall from a file the way applyCore does: only known keys of the same type, numbers clamped, and the
/// tile figures taken from the catalogue when the model is a built-in one
fn wall_from(x: &Value, file_s: &Map<String, Value>) -> Map<String, Value> {
    let mut w = wall_default();
    // like today's app, a wall starts from the file's own settings (wallFromS): older files kept the selected wall's
    // keys there, and a wall missing a key takes it from them
    for k in tables().wall_keys() {
        if k == "patImg" || k == "boxImg" {
            continue;
        }
        let (Some(v), Some(d)) = (file_s.get(k), w.get(k)) else {
            continue;
        };
        if !same_type(v, d) {
            continue;
        }
        let v = if v.is_number() {
            match clamp(k, v) {
                Some(v) => v,
                None => continue,
            }
        } else {
            v.clone()
        };
        w.insert(k.into(), v);
    }
    w.insert("zone".into(), json!(0));
    if let Some(x) = x.as_object() {
        if !x.contains_key("wred") {
            w.insert(
                "wred".into(),
                json!(if file_s.get("ret") == Some(&json!(false)) {
                    "None"
                } else {
                    "Loop"
                }),
            );
        }
        for k in tables().wall_keys() {
            let Some(v) = x.get(k) else { continue };
            if k == "patImg" || k == "boxImg" {
                // pictures are embedded data: URLs only
                if v.as_str()
                    .is_some_and(|s| s.len() > 11 && s[..11].eq_ignore_ascii_case("data:image/"))
                {
                    w.insert(k.into(), v.clone());
                }
                continue;
            }
            let Some(d) = w.get(k) else { continue };
            if !same_type(v, d) {
                continue;
            }
            let v = if v.is_number() {
                match clamp(k, v) {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                v.clone()
            };
            w.insert(k.into(), v);
        }
    }
    if let Some(m) = w
        .get("preset")
        .and_then(|p| p.as_str())
        .and_then(|p| tables().model(p))
    {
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
            w.insert(k.into(), num(v));
        }
    }
    // v2.7 renamed and removed some patterns
    let pat = w
        .get("pat")
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_string();
    let renamed = tables()
        .get("PAT_RENAME")
        .get(&pat)
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or(pat);
    let ok = tables().patterns().contains(&renamed.as_str());
    w.insert(
        "pat".into(),
        json!(if ok { renamed } else { "tileshade".into() }),
    );
    w
}

impl Default for Project {
    fn default() -> Self {
        let mut w = wall_default();
        w.insert("zone".into(), json!(0));
        let d = tables().defaults();
        let n = |k: &str| d.get(k).and_then(|v| v.as_i64()).unwrap_or(1920);
        Project {
            s: global_default(),
            cvs: vec![Canvas {
                name: "Canvas 1".into(),
                cw: n("cw"),
                ch: n("ch"),
                walls: vec![w],
                cur: 0,
            }],
            ac: 0,
            keep: Map::new(),
        }
    }
}

impl Project {
    pub fn canvas(&self) -> &Canvas {
        &self.cvs[self.ac]
    }
    pub fn canvas_mut(&mut self) -> &mut Canvas {
        &mut self.cvs[self.ac]
    }
    pub fn wall(&self) -> &Map<String, Value> {
        let c = self.canvas();
        &c.walls[c.cur]
    }
    pub fn wall_mut(&mut self) -> &mut Map<String, Value> {
        let c = self.canvas_mut();
        let i = c.cur;
        &mut c.walls[i]
    }

    /// Opens a project or saved session. Errors when it is not a TileSmith project (an object with S and a non-empty
    /// walls list), like openProjectAsk.
    pub fn from_json(text: &str) -> Result<Project, String> {
        let o: Value = serde_json::from_str(text)
            .map_err(|e| format!("not a TileSmith project file ({e})"))?;
        let os = o
            .get("S")
            .and_then(|v| v.as_object())
            .ok_or("not a TileSmith project file (no settings)")?;
        let ow = o
            .get("walls")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
            .ok_or("not a TileSmith project file (no LED walls)")?;
        let mut p = Project::default();
        // global settings: known keys of the same type, numbers clamped
        let d = tables().defaults();
        for (k, v) in os {
            if SKIP.contains(&k.as_str()) || tables().wall_keys().contains(&k.as_str()) {
                continue;
            }
            let Some(dv) = d.get(k) else { continue };
            if !same_type(v, dv) {
                continue;
            }
            let v = if v.is_number() {
                match clamp(k, v) {
                    Some(v) => v,
                    None => continue,
                }
            } else {
                v.clone()
            };
            p.s.insert(k.clone(), v);
        }
        if let Some(t) = p.s.get("tstyle").and_then(|v| v.as_str()) {
            if !tables()
                .get("TSTY")
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(t)))
            {
                p.s.insert("tstyle".into(), json!("Classic"));
            }
        }
        let walls = |list: &Vec<Value>| list.iter().map(|x| wall_from(x, os)).collect::<Vec<_>>();
        let cur = |c: Option<&Value>, n: usize| {
            (c.and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize).min(n.saturating_sub(1))
        };
        let lim = |k: &str, v: Option<&Value>| {
            let f = v
                .and_then(|v| v.as_f64())
                .filter(|f| f.is_finite())
                .map(|f| f.round())
                .unwrap_or(1920.0);
            let (lo, hi) = tables().limit(k).unwrap_or((16.0, 8192.0));
            f.clamp(lo, hi) as i64
        };
        let main_walls = walls(ow);
        let main_cur = cur(o.get("cur"), main_walls.len());
        let cw = lim("cw", os.get("cw"));
        let ch = lim("ch", os.get("ch"));
        match o
            .get("cvs")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
        {
            Some(list) => {
                let ac = (o.get("ac").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize)
                    .min(list.len() - 1);
                p.cvs = list
                    .iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let name: String = x
                            .get("name")
                            .and_then(|v| v.as_str())
                            .map(String::from)
                            .unwrap_or(format!("Canvas {}", i + 1))
                            .chars()
                            .take(40)
                            .collect();
                        if i == ac {
                            return Canvas {
                                name,
                                cw,
                                ch,
                                walls: main_walls.clone(),
                                cur: main_cur,
                            };
                        }
                        let ws = x
                            .get("walls")
                            .and_then(|v| v.as_array())
                            .filter(|a| !a.is_empty())
                            .map(walls)
                            .unwrap_or_else(|| vec![wall_default()]);
                        let c0 = cur(x.get("cur"), ws.len());
                        Canvas {
                            name,
                            cw: lim("cw", x.get("cw")),
                            ch: lim("ch", x.get("ch")),
                            walls: ws,
                            cur: c0,
                        }
                    })
                    .collect();
                p.ac = ac;
            }
            None => {
                p.cvs = vec![Canvas {
                    name: "Canvas 1".into(),
                    cw,
                    ch,
                    walls: main_walls,
                    cur: main_cur,
                }]
            }
        }
        for k in KEEP {
            if let Some(v) = o.get(k) {
                p.keep.insert(k.into(), v.clone());
            }
        }
        // like today's app: an unknown processor becomes None, and a file without the port capacity gets it from the
        // processor's spec
        let procs = tables().get("PROC");
        if procs.get(p.get_s("proc")).is_none() {
            p.s.insert("proc".into(), json!("None"));
        }
        if crate::wiring::proc_on(&p.s)
            && p.get_f("ppx") == 0.0
            && procs
                .get(p.get_s("proc"))
                .and_then(|m| m.get("px"))
                .is_some_and(|v| {
                    v.as_f64().is_some_and(|f| f != 0.0) || v.is_array() || v.is_object()
                })
        {
            p.apply_spec();
        }
        Ok(p)
    }

    /// The project as saved by today's app (stateObj plus the format line of saveProject).
    pub fn to_json(&self, saved_iso: &str) -> String {
        let mut s = self.s.clone();
        for (k, v) in self.wall() {
            if !SKIP.contains(&k.as_str()) {
                s.insert(k.clone(), v.clone());
            }
        }
        let c = self.canvas();
        s.insert("cw".into(), json!(c.cw));
        s.insert("ch".into(), json!(c.ch));
        let ser = |ws: &Vec<Map<String, Value>>| {
            Value::Array(ws.iter().map(|w| Value::Object(w.clone())).collect())
        };
        let mut o = Map::new();
        o.insert("format".into(), json!("TileSmith project"));
        o.insert("saved".into(), json!(saved_iso));
        o.insert("sv".into(), json!(24));
        o.insert("S".into(), Value::Object(s));
        o.insert("walls".into(), ser(&c.walls));
        o.insert("cur".into(), json!(c.cur));
        o.insert("ac".into(), json!(self.ac));
        o.insert(
            "cvs".into(),
            Value::Array(
                self.cvs
                    .iter()
                    .enumerate()
                    .map(|(i, x)| json!({"name": x.name, "cw": x.cw, "ch": x.ch, "cur": x.cur, "walls": if i == self.ac { Value::Null } else { ser(&x.walls) }}))
                    .collect(),
            ),
        );
        for k in KEEP {
            o.insert(
                k.into(),
                self.keep.get(k).cloned().unwrap_or(if k == "crew" {
                    json!([])
                } else if k == "ut" {
                    json!({})
                } else {
                    Value::Null
                }),
            );
        }
        serde_json::to_string(&Value::Object(o)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trip() {
        let p = Project::default();
        let q = Project::from_json(&p.to_json("2026-12-05T00:00:00Z")).unwrap();
        assert_eq!(p.wall(), q.wall());
        // pports defaults to 0 but its limit starts at 1, so reopening any save gives 1 (the same in today's app)
        let mut ps = p.s.clone();
        ps.insert("pports".into(), json!(1));
        assert_eq!(ps, q.s);
        assert_eq!(q.wall()["preset"], "Unilumin UpadIV 2.6");
    }

    #[test]
    fn clamps_and_rejects() {
        assert!(Project::from_json("{}").is_err());
        let p = Project::from_json(
            r#"{"S":{"cols":999,"pvolt":"x"},"walls":[{"cols":999,"rows":"3","pat":"nope"}]}"#,
        )
        .unwrap();
        assert_eq!(p.wall()["cols"], 64);
        assert_eq!(p.wall()["rows"], 4); // wrong type: default kept
        assert_eq!(p.wall()["pat"], "tileshade");
        assert_eq!(p.s["pvolt"], 120);
    }
}
