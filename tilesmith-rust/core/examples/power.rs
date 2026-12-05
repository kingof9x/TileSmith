//! Prints the power plan for each case read from stdin (JSON lines: {"s": settings, "walls": [...]}), to compare
//! with today's app (tools/power.js).
use serde_json::{json, Map, Value};
use std::io::BufRead;
use tilesmith_core::power::power_plan;

fn main() {
    for l in std::io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&l.unwrap()).unwrap();
        let s: Map<String, Value> = v["s"].as_object().unwrap().clone();
        let walls: Vec<Map<String, Value>> = v["walls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_object().unwrap().clone())
            .collect();
        let p = power_plan(&s, &walls, 0);
        let t = p.totals(&s);
        let circ: Vec<Value> = p
            .walls
            .iter()
            .flatten()
            .map(|c| {
                json!([
                    c.k,
                    c.tiles.iter().map(|e| [e.0, e.1]).collect::<Vec<_>>(),
                    (c.watts * 1000.0).round() as i64,
                    c.over,
                    p.c_label(c.k),
                    p.cab_name(p.c_cab(c.k)),
                    p.c_phases(c.k).join("")
                ])
            })
            .collect();
        let r = |x: f64| (x * 1000.0).round() as i64;
        println!(
            "{}",
            json!({"c": circ, "n": t.n, "cables": t.cables, "spare": t.spare, "watts": r(t.watts), "over": t.over,
            "ph": t.ph.iter().map(|(k, v)| format!("{k}:{}", r(*v))).collect::<Vec<_>>().join(","),
            "kinds": t.kinds.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(",")})
        );
    }
}
