// TileSmith interface mock-up in Slint (see ui/app.slint). Not part of the app.
slint::include_modules!();

/// The system accent colour as RGB, or None (then the mock-up uses TileSmith blue).
/// Windows: the colour picked under Settings › Personalization › Colors (the same value Windows itself paints with).
/// MOCK_ACCENT=#rrggbb overrides it, for screenshots on other systems.
pub fn accent() -> Option<(u8, u8, u8)> {
    if let Ok(h) = std::env::var("MOCK_ACCENT") {
        let n = u32::from_str_radix(h.trim_start_matches('#'), 16).ok()?;
        return Some(((n >> 16) as u8, (n >> 8) as u8, n as u8));
    }
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        // AccentColorMenu is the accent itself, stored as 0xAABBGGRR
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent").ok()?;
        let v: u32 = k.get_value("AccentColorMenu").ok()?;
        return Some((v as u8, (v >> 8) as u8, (v >> 16) as u8));
    }
    #[allow(unreachable_code)]
    None
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).unwrap();
    AppWindow::new().unwrap().run().unwrap();
}
