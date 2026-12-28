//! Draws test patterns for the default wall into PNG files, to compare with today's app (tools/compare.sh).
//! cargo run --release -p tilesmith-render --example pattern -- OUTDIR [pattern...]
use serde_json::json;
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::project::wall_default;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = std::path::PathBuf::from(a.first().cloned().unwrap_or("rust-out".into()));
    std::fs::create_dir_all(&out).unwrap();
    let pats: Vec<String> = if a.len() > 1 {
        a[1..].to_vec()
    } else {
        tilesmith_core::tables()
            .patterns()
            .iter()
            .map(|s| s.to_string())
            .collect()
    };
    for pat in pats {
        let mut m = wall_default();
        m.insert("pat".into(), json!(pat));
        m.insert("shadeC".into(), json!("#3f8080"));
        // WALL='{"pfit":"Fit inside wall"}' changes the wall's settings, like tools/golden.js
        if let Some(x) = std::env::var("WALL").ok().and_then(|s| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&s).ok()
        }) {
            m.extend(x);
        }
        let p = pieces(&W::of(&m));
        let mut pm = tiny_skia::Pixmap::new(p.bw as u32, p.bh as u32).unwrap();
        let mut s = tilesmith_core::Project::default().s;
        // SET='{"proc":"...","ppx":500000}' changes the global settings, like tools/golden.js
        if let Some(x) = std::env::var("SET").ok().and_then(|v| {
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&v).ok()
        }) {
            s.extend(x);
        }
        let walls = vec![m.clone()];
        let cids = tilesmith_core::wiring::cab_ids(&s, &walls);
        let ctx = tilesmith_render::Ctx {
            s: &s,
            cids: &cids[0],
        };
        tilesmith_render::pat(&mut pm, &ctx, &m, &pat, p.bw as f64, p.bh as f64, 0.0);
        let name: String = pat
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        pm.save_png(out.join(format!("{name}.png"))).unwrap();
    }
}
