//! cargo run --release -p tilesmith-render --example animbench -- project.json [frames]
//! times Anim::new and Anim::step on a project (the CPU drawing of a moving canvas)
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = tilesmith_core::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(30);
    let c = p.canvas();
    let t00: f64 = std::env::var("T0")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(1.0);
    if std::env::var_os("BUILD").is_some() {
        tilesmith_render::build::sync(0.0, &p.s, tilesmith_render::build::end_of(c, p.ac));
        tilesmith_render::build::start(0.0);
        if let Some(tt) = std::env::var("STATE")
            .ok()
            .and_then(|x| x.parse::<f64>().ok())
        {
            if let Some((_, v)) = tilesmith_render::build::state(c, p.ac, tt) {
                for (i, w) in v.iter().enumerate() {
                    eprintln!(
                        "w{i} cnt {} n {} ph {:?} done {}",
                        w.cnt,
                        w.n,
                        w.ph,
                        w.done()
                    );
                }
            }
        }
        if std::env::var_os("SCAN").is_some() {
            let mut last = 0;
            let mut t = 0.0;
            while t < tilesmith_render::build::end_of(c, p.ac) + 2.0 {
                let k = tilesmith_render::sig(c, &p.s, p.ac, t);
                if k != last {
                    eprintln!("sig change at {t:.1}");
                    last = k;
                }
                t += 0.25;
            }
        }
        eprintln!(
            "build ends at {:.1} s",
            tilesmith_render::build::end_of(c, p.ac)
        );
    }
    let t0 = std::time::Instant::now();
    let mut an = tilesmith_render::Anim::new(c, &p.s, p.ac, t00).expect("nothing moves");
    eprintln!("new {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    let t0 = std::time::Instant::now();
    for i in 0..n {
        an.step(c, &p.s, t00 + i as f64 / 60.0);
    }
    eprintln!(
        "step avg {:.1} ms",
        t0.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
    if let Ok(o) = std::env::var("PNG") {
        an.frame.save_png(o).unwrap();
    }
    // REAL=seconds: play the build in real time like the app (set up again when sig() changes), frame time stats
    if let Some(secs) = std::env::var("REAL")
        .ok()
        .and_then(|x| x.parse::<f64>().ok())
    {
        let start = std::time::Instant::now();
        let mut an = tilesmith_render::Anim::new(c, &p.s, p.ac, t00).unwrap();
        let mut sg = tilesmith_render::sig(c, &p.s, p.ac, t00);
        let mut v = vec![];
        let mut news = 0;
        while start.elapsed().as_secs_f64() < secs {
            let t = t00 + start.elapsed().as_secs_f64();
            let f0 = std::time::Instant::now();
            let k = tilesmith_render::sig(c, &p.s, p.ac, t);
            if std::env::var_os("PROF").is_some() {
                eprintln!("sig {:.1}", f0.elapsed().as_secs_f64() * 1e3);
            }
            if k != sg {
                sg = k;
                news += 1;
                if std::env::var_os("SYNC").is_some() {
                    match tilesmith_render::Anim::new_after(c, &p.s, p.ac, t, Some(&mut an)) {
                        Some(a) => an = a,
                        None => break,
                    }
                } else {
                    an.renew(c, &p.s, t);
                    an.step(c, &p.s, t);
                }
            } else {
                an.step(c, &p.s, t);
            }
            if an.dead() {
                match tilesmith_render::Anim::new(c, &p.s, p.ac, t) {
                    Some(a) => an = a,
                    None => break,
                }
            }
            v.push(f0.elapsed().as_secs_f64() * 1000.0);
        }
        let n = v.len();
        let avg = v.iter().sum::<f64>() / n as f64;
        let mut w = v.clone();
        w.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("real: {n} frames, avg {avg:.1} ms, p95 {:.1}, max {:.1}, over 33 ms: {}, set-ups {news}",
            w[n * 95 / 100], w[n - 1], v.iter().filter(|x| **x > 33.3).count());
        if std::env::var_os("SLOW").is_some() {
            for (i, x) in v.iter().enumerate() {
                if *x > 33.3 {
                    eprint!("{i}:{x:.0} ");
                }
            }
            eprintln!();
        }
    }
}
