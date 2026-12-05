use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let w = slint_mock::AppWindow::new()?;
    // MOCK_SIZE=412x880 opens a phone-sized window (for screenshots)
    if let Some((a, b)) = std::env::var("MOCK_SIZE").ok().as_deref().and_then(|s| s.split_once('x')) {
        w.window().set_size(slint::LogicalSize::new(a.parse().unwrap_or(1600.0), b.parse().unwrap_or(900.0)));
    }
    w.run()
}
