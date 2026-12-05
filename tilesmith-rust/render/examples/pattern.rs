//! Draws test patterns for the default wall into PNG files, to compare with today's app (tools/compare.sh).
//! cargo run --release -p tilesmith-render --example pattern -- OUTDIR [pattern...]
use serde_json::json;
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::project::wall_default;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = std::path::PathBuf::from(a.first().cloned().unwrap_or("rust-out".into()));
    std::fs::create_dir_all(&out).unwrap();
    let pats: Vec<String> = if a.len() > 1 { a[1..].to_vec() } else { tilesmith_core::tables().patterns().iter().map(|s| s.to_string()).collect() };
    for pat in pats {
        let mut m = wall_default();
        m.insert("pat".into(), json!(pat));
        m.insert("shadeC".into(), json!("#3f8080"));
        let p = pieces(&W::of(&m));
        let mut pm = tiny_skia::Pixmap::new(p.bw as u32, p.bh as u32).unwrap();
        tilesmith_render::pattern(&mut pm, &m, &pat, p.bw as f64, p.bh as f64);
        let name: String = pat.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        pm.save_png(out.join(format!("{name}.png"))).unwrap();
    }
}
