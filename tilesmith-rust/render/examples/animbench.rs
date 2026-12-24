//! cargo run --release -p tilesmith-render --example animbench -- project.json [frames]
//! times Anim::new and Anim::step on a project (the CPU drawing of a moving canvas)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(30);
    let c = p.canvas();
    let t00: f64 = std::env::var("T0").ok().and_then(|x| x.parse().ok()).unwrap_or(1.0);
    if std::env::var_os("BUILD").is_some() {
        tilesmith_render::build::sync(0.0, &p.s, tilesmith_render::build::end_of(c, p.ac));
        tilesmith_render::build::start(0.0);
    }
    let t0 = std::time::Instant::now();
    let mut an = tilesmith_render::Anim::new(c, &p.s, p.ac, t00).expect("nothing moves");
    eprintln!("new {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    let t0 = std::time::Instant::now();
    for i in 0..n {
        an.step(c, &p.s, t00 + i as f64 / 60.0);
    }
    eprintln!("step avg {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0 / n as f64);
    if let Ok(o) = std::env::var("PNG") { an.frame.save_png(o).unwrap(); }
}
