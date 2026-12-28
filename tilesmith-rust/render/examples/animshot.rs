//! cargo run --release -p tilesmith-render --example animshot -- project.json t0 frames out.png [dt] [style]
//! plays the LED build from t0 like the window does (two pictures drawn in turn, set up again when walls start or
//! finish) and saves the last frame: for comparing the CPU drawing before and after a change
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut p =
        tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let t0: f64 = a[2].parse().unwrap();
    let n: usize = a[3].parse().unwrap();
    let dt: f64 = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(1.0 / 30.0);
    if let Some(st) = a.get(6) {
        p.s.insert("tstyle".into(), serde_json::Value::from(st.as_str()));
    }
    let c = p.canvas();
    tilesmith_render::build::sync(0.0, &p.s, tilesmith_render::build::end_of(c, p.ac));
    tilesmith_render::build::start(0.0);
    let mut an = tilesmith_render::Anim::new(c, &p.s, p.ac, t0).expect("nothing moves");
    let f = an.take_frame();
    let mut bufs = [f.clone(), f];
    let mut sg = tilesmith_render::sig(c, &p.s, p.ac, t0);
    let mut j = 0;
    for i in 0..n {
        let t = t0 + (i + 1) as f64 * dt;
        let k = tilesmith_render::sig(c, &p.s, p.ac, t);
        if k != sg && std::env::var_os("RENEW").is_some() {
            // set up again in the background while frames go on (as the window does)
            sg = k;
            an.renew(c, &p.s, t);
            while an.renewing() {
                j = 1 - j;
                let b = &mut bufs[j];
                let (w, h) = (b.width(), b.height());
                an.step_into(c, &p.s, t, b.data_mut(), w, h);
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        if k != sg {
            sg = k;
            an = tilesmith_render::Anim::new(c, &p.s, p.ac, t).expect("nothing moves");
            let f = an.take_frame();
            bufs = [f.clone(), f];
        }
        j = 1 - j;
        let b = &mut bufs[j];
        let (w, h) = (b.width(), b.height());
        an.step_into(c, &p.s, t, b.data_mut(), w, h);
    }
    bufs[j].save_png(&a[4]).unwrap();
}
