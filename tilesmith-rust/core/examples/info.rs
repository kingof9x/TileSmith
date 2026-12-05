//! Prints the Engineering data sections for each case read from stdin (JSON lines: {"s": settings, "walls": [...],
//! "cw": w, "ch": h}), to compare with today's app (tools/info.js).
use serde_json::{Map, Value};
use std::io::BufRead;
use tilesmith_core::{info, Canvas, Project};

fn main() {
    for l in std::io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&l.unwrap()).unwrap();
        let mut p = Project::default();
        for (k, x) in v["s"].as_object().unwrap() {
            p.s.insert(k.clone(), x.clone());
        }
        let walls: Vec<Map<String, Value>> = v["walls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_object().unwrap().clone())
            .collect();
        p.cvs = vec![Canvas {
            name: "Canvas 1".into(),
            cw: v["cw"].as_i64().unwrap(),
            ch: v["ch"].as_i64().unwrap(),
            walls,
            cur: 0,
        }];
        if let Some(rc) = v
            .get("rc")
            .filter(|r| r.as_object().is_some_and(|o| !o.is_empty()))
        {
            p.keep.insert("rc".into(), rc.clone());
        }
        // Rebalance after every wiring change: today's app balances inside info()
        tilesmith_core::ds::ds_sync(&mut p);
        let mut t = info::sections_text(&p);
        for (x, _) in info::fit_check(&p) {
            t += &format!("cov {x}\n");
        }
        t += &tilesmith_core::export::resolume_xml(&p, 0, false, 1000);
        t += &tilesmith_core::export::resolume_xml(&p, 0, true, 1000);
        for pr in tilesmith_core::labels::label_list(&p) {
            for l in pr {
                t += &format!(
                    "L|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
                    l.big,
                    l.tag,
                    l.lines.join("/"),
                    l.kind,
                    l.col,
                    l.fill,
                    l.ft,
                    l.fs,
                    l.tint,
                    l.wall_on,
                    l.wall.i,
                    l.wall.name,
                    l.wall.col
                );
            }
        }
        let mut zs = vec![None];
        zs.extend(tilesmith_core::sets::zones(&p).iter().map(|z| Some(z.id)));
        for z in zs {
            for (d, r) in tilesmith_core::pull::pull_items(&p, z) {
                t += &format!("D {d}\n");
                for (a, b, c) in r {
                    t += &format!("I {a}|{b}|{c}\n");
                }
            }
        }
        t += &format!("S {}\n", tilesmith_core::pull::b_sub(&p));
        match tilesmith_core::proccfg::config_files(&p) {
            Ok(c) => {
                t += &format!("C {} \n", c.name);
                for (n, d) in &c.files {
                    let scr = n.ends_with(".scr") || n.ends_with(".rcfg") || n.ends_with(".rcfgx");
                    t += &format!(
                        "F {n}\n{}\n",
                        if scr {
                            d.iter().map(|b| format!("{b:02x}")).collect::<String>()
                        } else {
                            String::from_utf8_lossy(d).to_string()
                        }
                    );
                }
            }
            Err(m) => t += &format!("C  {m}\n"),
        }
        println!("{}", serde_json::to_string(&t).unwrap());
    }
}
