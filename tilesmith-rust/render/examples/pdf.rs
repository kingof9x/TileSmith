//! Writes the Export PDF (or with "binder" / "cid" as the third argument, the binder or the cabinet ID sheet) of a
//! project file: cargo run --release -p tilesmith-render --example pdf -- in.json out.pdf [binder|cid|labels]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let st = "12/5/2026, 3:02:11 PM";
    let (b, n) = match a.get(3).map(|s| s.as_str()) {
        Some("binder") => tilesmith_render::binder::export_binder(&p, true, st).unwrap(),
        Some("cid") => tilesmith_render::binder::cid_pdf(&p, true),
        Some("labels") => tilesmith_render::pdf::labels_pdf(&p),
        Some(f @ ("svg" | "psd")) => {
            let k = tilesmith_render::layers::lyr_keys(&p);
            let g = a.get(4).map(|s| s.as_str()).unwrap_or("A");
            let b = if f == "svg" {
                tilesmith_render::layers::lyr_svg(&p, 0, &k, g)
            } else {
                tilesmith_render::layers::lyr_psd(&p, 0, &k, g)
            };
            (b, k.len())
        }
        _ => tilesmith_render::pdf::export_pdf(&p, true, st).unwrap(),
    };
    std::fs::write(&a[2], b).unwrap();
    println!("{n} pages");
}
