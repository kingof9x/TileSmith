//! Renders the selected canvas of a project file with its tile faults at clock T, to compare with today's app
//! (tools/faults.js). With WALL, KEY and REPAIR_TIME, that wall's Fix glitch repair of that tile is drawn too, that many
//! seconds in (technicians crew numbers 0 and 1).
//! cargo run --release -p tilesmith-render --example faults -- PROJECT OUT.png T [WALL KEY REPAIR_TIME]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let t: f64 = a[2].parse().unwrap();
    tilesmith_render::crew::set_crew(p.keep.get("crew"));
    tilesmith_render::crew::set_logo(p.keep.get("logo").and_then(|v| v.as_str()));
    if a.len() >= 6 {
        let i: usize = a[3].parse().unwrap();
        tilesmith_render::repair::test_job(p.ac, i, vec![a[4].clone()], 0, a[5].parse().unwrap(), t);
    }
    tilesmith_render::render_at(p.canvas(), &p.s, p.ac, t).save_png(&a[1]).unwrap();
}
