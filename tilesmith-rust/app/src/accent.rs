//! The system accent colour (Windows: Settings › Personalization › Colors), read again every 2 s so a change shows
//! straight away. Without one (other systems, or none set) the window uses TileSmith blue.
use crate::{AppWindow, C};
use slint::ComponentHandle;

/// the accent as RGB, or None
pub fn accent() -> Option<(u8, u8, u8)> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        // AccentColorMenu is the accent itself, stored as 0xAABBGGRR
        let k = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent")
            .ok()?;
        let v: u32 = k.get_value("AccentColorMenu").ok()?;
        return Some((v as u8, (v >> 8) as u8, (v >> 16) as u8));
    }
    #[allow(unreachable_code)]
    None
}

pub fn follow(ui: &AppWindow) {
    let w = ui.as_weak();
    let set = move || {
        if let Some(ui) = w.upgrade() {
            let c = accent()
                .map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b))
                .unwrap_or(slint::Color::from_argb_u8(0, 0, 0, 0));
            ui.global::<C>().set_sys_accent(c);
        }
    };
    set();
    let t = slint::Timer::default();
    t.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(2),
        set,
    );
    std::mem::forget(t); // runs for the whole session
}
