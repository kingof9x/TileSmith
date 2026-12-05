use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let w = slint_mock::AppWindow::new()?;
    // MOCK_SIZE=412x880 opens a phone-sized window (for screenshots)
    if let Some((a, b)) = std::env::var("MOCK_SIZE").ok().as_deref().and_then(|s| s.split_once('x')) {
        w.window().set_size(slint::LogicalSize::new(a.parse().unwrap_or(1600.0), b.parse().unwrap_or(900.0)));
    }
    match std::env::var("MOCK_SCHEME").as_deref() {
        Ok("dark") => w.set_force_scheme(1),
        Ok("light") => w.set_force_scheme(2),
        _ => {}
    }
    // the system accent colour, read again every 2 s so a change in Windows settings shows straight away
    let set = {
        let w = w.as_weak();
        move || {
            if let Some(w) = w.upgrade() {
                let c = slint_mock::accent().map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b)).unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0));
                w.global::<slint_mock::C>().set_sys_accent(c);
            }
        }
    };
    set();
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(2), set);
    w.run()
}
