//! The built-in tables copied from today's app by tools/extract.js (data/tables.json): tile models (P), processors
//! (PROC), defaults (S_DEF), number limits (LIM), the per-wall keys (WK), test patterns (PAT_LIST) and the rest.
use serde_json::{Map, Value};
use std::sync::OnceLock;

pub struct Tables {
    pub all: Map<String, Value>,
}

/// One tile model as the manufacturer prints it: [width mm, height mm, pixels wide, pixels high, pitch mm, kg, max W, depth mm]
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Model {
    pub wmm: f64,
    pub hmm: f64,
    pub pxw: f64,
    pub pxh: f64,
    pub pitch: f64,
    pub kg: f64,
    pub wmax: f64,
    pub dmm: f64,
}

impl Tables {
    pub fn get(&self, k: &str) -> &Value {
        self.all.get(k).unwrap_or(&Value::Null)
    }
    /// default settings (S_DEF)
    pub fn defaults(&self) -> &Map<String, Value> {
        self.get("S_DEF").as_object().expect("S_DEF")
    }
    /// keys every wall has its own copy of (WK)
    pub fn wall_keys(&self) -> Vec<&str> {
        self.get("WK")
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default()
    }
    /// number limits [min, max] (LIM)
    pub fn limit(&self, k: &str) -> Option<(f64, f64)> {
        let l = self.get("LIM").get(k)?.as_array()?;
        Some((l.first()?.as_f64()?, l.get(1)?.as_f64()?))
    }
    pub fn model(&self, name: &str) -> Option<Model> {
        let a = self.get("P").get(name)?.as_array()?;
        let f = |i: usize| a.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0);
        Some(Model {
            wmm: f(0),
            hmm: f(1),
            pxw: f(2),
            pxh: f(3),
            pitch: f(4),
            kg: f(5),
            wmax: f(6),
            dmm: f(7),
        })
    }
    /// tile model names in catalogue order
    pub fn model_names(&self) -> Vec<&str> {
        self.get("P")
            .as_object()
            .map(|o| o.keys().map(|k| k.as_str()).collect())
            .unwrap_or_default()
    }
    pub fn patterns(&self) -> Vec<&str> {
        self.get("PAT_LIST")
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default()
    }
}

pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| Tables {
        all: serde_json::from_str(include_str!("../../data/tables.json"))
            .expect("data/tables.json"),
    })
}
