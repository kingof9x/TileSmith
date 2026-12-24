//! Renders the selected canvas of a project file to PNG, to compare with today's app (tools/canvas.js). With a build
//! time (seconds at speed 1) the LED build is drawn as it is at that moment (at clock 0), and each wall's build state
//! is printed as JSON (tools/build.js sets today's app to the same state).
//! cargo run --release -p tilesmith-render --example canvas -- PROJECT.tilesmith OUT.png [BUILD_TIME]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let pic = match a.get(2).and_then(|u| u.parse::<f64>().ok()) {
        Some(u) => {
            use tilesmith_render::build;
            tilesmith_render::crew::set_crew(p.keep.get("crew"));
            tilesmith_render::crew::set_logo(p.keep.get("logo").and_then(|v| v.as_str()));
            build::set_time(Some(Some(u)));
            if let Some((_, v)) = build::state(p.canvas(), p.ac, 0.0) {
                let w: Vec<String> = v
                    .iter()
                    .map(|w| {
                        format!(
                            r#"{{"ph":"{}","t":{},"i":{},"inst":{},"m":{},"sp":{}}}"#,
                            format!("{:?}", w.ph).to_lowercase(),
                            w.pt,
                            w.i,
                            w.cnt,
                            w.m,
                            w.spark.map(|(k, a)| format!("[{k},{a}]")).unwrap_or("null".into())
                        )
                    })
                    .collect();
                println!("[{}]", w.join(","));
            }
            tilesmith_render::render_at(p.canvas(), &p.s, p.ac, 0.0)
        }
        None => tilesmith_render::render(p.canvas(), &p.s, p.ac),
    };
    pic.save_png(&a[1]).unwrap();
}
