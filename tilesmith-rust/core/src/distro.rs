//! Power supplies (S.dists): distros and house power. Ported from dsSan(), dsSanAll(), supVolts() and the dadd / hadd
//! / drm actions of distAct() in index.html.
use crate::catalog::tables;
use crate::project::Project;
use serde_json::{json, Map, Value};

/// the system names (PSYS) in order
pub fn systems() -> Vec<String> {
    tables()
        .get("PSYS")
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

fn psys(name: &str) -> (i64, i64, i64) {
    let s = tables().get("PSYS").get(name);
    let g = |k: &str| {
        s.and_then(|s| s.get(k))
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
    };
    (g("ph"), g("ln"), g("ll"))
}

/// supVolts(): a supply's circuit voltages: line to neutral or line to line on a 3-phase / split-phase distro; any
/// common one on a single phase supply or house power
pub fn sup_volts(d: &Map<String, Value>) -> Vec<i64> {
    let sys = d
        .get("sys")
        .and_then(|v| v.as_str())
        .unwrap_or("Single phase");
    let (ph, ln, ll) = psys(if tables().get("PSYS").get(sys).is_none() {
        "Single phase"
    } else {
        sys
    });
    if d.get("type").and_then(|v| v.as_str()) != Some("house") && ph > 1 {
        vec![ln, ll]
    } else {
        vec![100, 110, 120, 220, 230, 240]
    }
}

/// dsSan(d, i): a supply with every field present and in range
pub fn ds_san(d: &Value, i: usize) -> Map<String, Value> {
    let e = Map::new();
    let d = d.as_object().unwrap_or(&e);
    let h = d.get("type").and_then(|v| v.as_str()) == Some("house");
    let n = |k: &str, a: f64, b: f64, df: f64| -> Value {
        match d.get(k).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        }) {
            Some(v) if v.is_finite() => json!(v.round().clamp(a, b) as i64),
            _ => json!(df as i64),
        }
    };
    let id = d
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 20
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .map(String::from)
        .unwrap_or(format!("d{}", i + 1));
    let name: String = match d.get("name") {
        None | Some(Value::Null) => {
            if h {
                "House power".into()
            } else {
                format!("Distro {}", i + 1)
            }
        }
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    let sys_in = d.get("sys").and_then(|v| v.as_str()).unwrap_or("");
    let sys = if h {
        "Single phase".to_string()
    } else if tables().get("PSYS").get(sys_in).is_some() {
        sys_in.to_string()
    } else {
        systems().first().cloned().unwrap_or_default()
    };
    let map = d
        .get("map")
        .and_then(|v| v.as_str())
        .filter(|m| m.len() == 6 && m.chars().all(|c| "ABC".contains(c)))
        .unwrap_or("ABCABC");
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    o.insert("type".into(), json!(if h { "house" } else { "distro" }));
    o.insert(
        "name".into(),
        json!(name.chars().take(30).collect::<String>()),
    );
    o.insert("sys".into(), json!(sys));
    o.insert("amps".into(), n("amps", 1.0, 4000.0, 100.0));
    o.insert(
        "soca".into(),
        if h {
            json!(0)
        } else {
            n("soca", 0.0, 24.0, 4.0)
        },
    );
    o.insert(
        "l2130".into(),
        if h {
            json!(0)
        } else {
            n("l2130", 0.0, 24.0, 2.0)
        },
    );
    o.insert(
        "l1430".into(),
        if h {
            json!(0)
        } else {
            n("l1430", 0.0, 24.0, 0.0)
        },
    );
    o.insert(
        "edison".into(),
        n("edison", 0.0, 48.0, if h { 12.0 } else { 6.0 }),
    );
    o.insert("zone".into(), n("zone", 0.0, 9999.0, 0.0));
    o.insert("map".into(), json!(map));
    o.insert(
        "cb".into(),
        n("cb", 1.0, 400.0, if h { 15.0 } else { 20.0 }),
    );
    o.insert(
        "outl".into(),
        n("outl", 0.0, 48.0, if h { 2.0 } else { 0.0 }),
    );
    o.insert("hb".into(), n("hb", 1.0, 400.0, 20.0));
    let vs = sup_volts(&o);
    let (_, ln, _) = psys(&sys);
    let cv = d
        .get("cv")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .map(|v| v as i64);
    o.insert(
        "cv".into(),
        json!(match cv {
            Some(v) if vs.contains(&v) => v,
            _ if vs.contains(&ln) => ln,
            _ => 120,
        }),
    );
    o
}

impl Project {
    fn dists(&self) -> Vec<Value> {
        self.s
            .get("dists")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    }

    /// dsSanAll(): every supply sanitised, at most 12, ids unique
    fn put_dists(&mut self, l: Vec<Value>) {
        let mut out: Vec<Map<String, Value>> = l
            .iter()
            .take(12)
            .enumerate()
            .map(|(i, d)| ds_san(d, i))
            .collect();
        let mut seen = std::collections::HashSet::new();
        for (i, d) in out.iter_mut().enumerate() {
            let mut j = i + 1;
            let mut id = d["id"].as_str().unwrap_or("").to_string();
            while seen.contains(&id) {
                j += 1;
                id = format!("d{j}");
            }
            d.insert("id".into(), json!(id));
            seen.insert(id);
        }
        self.s.insert(
            "dists".into(),
            Value::Array(out.into_iter().map(Value::Object).collect()),
        );
    }

    /// dadd / hadd: a new distro or house power. The first house power feeds every wall over Edison cables when no
    /// wall has a distro.
    pub fn dist_add(&mut self, house: bool) -> Result<(), String> {
        let mut l = self.dists();
        if l.len() >= 12 {
            return Err("Up to 12 supplies.".into());
        }
        let has = |id: &str| {
            l.iter()
                .any(|d| d.get("id").and_then(|v| v.as_str()) == Some(id))
        };
        let mut j = l.len() + 1;
        while has(&format!("d{j}")) {
            j += 1;
        }
        let nm = if house { "House power" } else { "Distro" };
        let mut k = l
            .iter()
            .filter(|d| (d.get("type").and_then(|v| v.as_str()) == Some("house")) == house)
            .count()
            + 1;
        let name = |k: usize| {
            if house && k == 1 {
                nm.to_string()
            } else {
                format!("{nm} {k}")
            }
        };
        while l
            .iter()
            .any(|d| d.get("name").and_then(|v| v.as_str()) == Some(&name(k)))
        {
            k += 1;
        }
        let id = format!("d{j}");
        let i = l.len();
        l.push(Value::Object(ds_san(
            &json!({"id": id, "type": if house { "house" } else { "distro" }, "name": name(k)}),
            i,
        )));
        let any_distro = {
            let s = &self.s;
            let first = l.first().cloned();
            self.canvas().walls.iter().any(|w| {
                let f = w.get("pfeed").and_then(|v| v.as_str()).unwrap_or("");
                let d = l
                    .iter()
                    .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(f))
                    .cloned()
                    .or(first.clone());
                let _ = s;
                d.is_some_and(|d| d.get("type").and_then(|v| v.as_str()) != Some("house"))
            })
        };
        self.put_dists(l);
        if house && !any_distro {
            for w in &mut self.canvas_mut().walls {
                w.insert("pfeed".into(), json!(id));
                w.insert(
                    "pdt".into(),
                    json!("powerCON to Edison (1 circuit per cable)"),
                );
            }
        }
        Ok(())
    }

    /// drm: removes supply i and unpatches its cables
    pub fn dist_rm(&mut self, i: usize) {
        let mut l = self.dists();
        if i >= l.len() {
            return;
        }
        let d = l.remove(i);
        let id = d
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(pc) = self.s.get_mut("pcab").and_then(|v| v.as_object_mut()) {
            pc.retain(|_, v| v.get("d").and_then(|x| x.as_str()) != Some(&id));
        }
        self.put_dists(l);
    }

    /// edits one field of supply i (the distro cards' inputs)
    pub fn dist_set(&mut self, i: usize, k: &str, text: &str) -> bool {
        let mut l = self.dists();
        let Some(d) = l.get_mut(i).and_then(|d| d.as_object_mut()) else {
            return false;
        };
        let v = match k {
            "name" | "sys" | "type" => json!(text),
            "map" => {
                let m: String = text
                    .to_uppercase()
                    .chars()
                    .filter(|c| "ABC".contains(*c))
                    .collect();
                if m.len() != 6 {
                    return false;
                }
                json!(m)
            }
            _ => match text.trim().parse::<f64>() {
                Ok(f) if f.is_finite() => json!(f),
                _ => return false,
            },
        };
        d.insert(k.into(), v);
        self.put_dists(l);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplies() {
        let mut p = Project::default();
        p.dist_add(false).unwrap();
        p.dist_add(true).unwrap();
        let l = p.s["dists"].as_array().unwrap().clone();
        assert_eq!(l[0]["name"], json!("Distro 1"));
        assert_eq!(l[0]["cv"], json!(120));
        assert_eq!(l[1]["name"], json!("House power"));
        assert_eq!(l[1]["id"], json!("d2"));
        assert!(p.dist_set(0, "sys", "230/400 V 3-phase wye"));
        assert_eq!(p.s["dists"][0]["cv"], json!(230));
        assert!(!p.dist_set(0, "map", "ABX"));
        p.dist_rm(0);
        assert_eq!(p.s["dists"].as_array().unwrap().len(), 1);
    }
}
