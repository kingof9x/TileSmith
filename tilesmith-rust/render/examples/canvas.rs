//! Renders the selected canvas of a project file to PNG, to compare with today's app (tools/canvas.js).
//! cargo run --release -p tilesmith-render --example canvas -- PROJECT.tilesmith OUT.png
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    tilesmith_render::render(p.canvas(), &p.s, p.ac)
        .save_png(&a[1])
        .unwrap();
}
