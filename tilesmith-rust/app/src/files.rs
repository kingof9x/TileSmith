//! Project files (.tilesmith), the autosaved session and PNG export.
//! The session is kept in the same TileSmith settings folder as today's app, but in its own file
//! (state-rust.json), so the two apps can be tested side by side without overwriting each other.
use std::path::PathBuf;
use tilesmith_core::Project;

fn now_iso() -> String {
    // seconds since 1970 as an ISO date (UTC), without a date library
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// days since 1970-01-01 -> (year, month, day)
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

fn settings_dir() -> Option<PathBuf> {
    let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
    if cfg!(windows) {
        home("APPDATA").map(|p| p.join("TileSmith"))
    } else if cfg!(target_os = "macos") {
        home("HOME").map(|p| p.join("Library/Application Support/TileSmith"))
    } else if cfg!(target_os = "android") {
        None
    } else {
        home("XDG_CONFIG_HOME").or_else(|| home("HOME").map(|p| p.join(".config"))).map(|p| p.join("TileSmith"))
    }
}

pub fn autoload() -> Option<Project> {
    let f = settings_dir()?.join("state-rust.json");
    Project::from_json(&std::fs::read_to_string(f).ok()?).ok()
}

pub fn autosave(p: &Project) {
    let Some(d) = settings_dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let (f, tmp) = (d.join("state-rust.json"), d.join("state-rust.json.tmp"));
    // written to a temporary file first, so a crash mid-write leaves the last save intact
    if std::fs::write(&tmp, p.to_json(&now_iso())).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

fn stamp() -> String {
    let i = now_iso();
    format!("{}{}{}-{}{}", &i[0..4], &i[5..7], &i[8..10], &i[11..13], &i[14..16])
}

#[cfg(not(target_os = "android"))]
pub fn open() -> Option<Result<(Project, String), String>> {
    let f = rfd::FileDialog::new().add_filter("TileSmith project", &["tilesmith", "json"]).pick_file()?;
    let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Some(std::fs::read_to_string(&f).map_err(|e| format!("Could not read {name}: {e}")).and_then(|t| Project::from_json(&t).map_err(|e| format!("{name} is {e}"))).map(|p| (p, name)))
}

#[cfg(not(target_os = "android"))]
pub fn save(p: &Project) -> Option<Result<String, String>> {
    let f = rfd::FileDialog::new().add_filter("TileSmith project", &["tilesmith"]).set_file_name(format!("TileSmith-project-{}.tilesmith", stamp())).save_file()?;
    Some(std::fs::write(&f, p.to_json(&now_iso())).map(|_| format!("Saved {}", f.display())).map_err(|e| format!("Could not save the project: {e}")))
}

#[cfg(not(target_os = "android"))]
pub fn export_png(p: &Project) -> Option<Result<String, String>> {
    let c = p.canvas();
    let f = rfd::FileDialog::new().add_filter("PNG picture", &["png"]).set_file_name(format!("TileSmith-{}x{}-{}.png", c.cw, c.ch, &stamp()[..8])).save_file()?;
    let pm = tilesmith_render::render(c, &p.s, p.ac);
    Some(pm.save_png(&f).map(|_| format!("Saved {}", f.display())).map_err(|e| format!("Could not save the picture: {e}")))
}

/// asks for a picture and returns it as a PNG data: URL no bigger than max × max (the pattern and logo uploads)
#[cfg(not(target_os = "android"))]
pub fn pick_image(max: u32) -> Option<Result<String, String>> {
    let f = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file()?;
    let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Some(std::fs::read(&f).map_err(|e| format!("Could not read {name}: {e}")).and_then(|b| tilesmith_render::img::file_data_url(&b, max).map_err(|e| format!("{name} is {e}"))))
}

// phones: file picking comes with the phone milestone
#[cfg(target_os = "android")]
pub fn pick_image(_: u32) -> Option<Result<String, String>> {
    None
}
#[cfg(target_os = "android")]
pub fn open() -> Option<Result<(Project, String), String>> {
    None
}
#[cfg(target_os = "android")]
pub fn save(_: &Project) -> Option<Result<String, String>> {
    None
}
#[cfg(target_os = "android")]
pub fn export_png(_: &Project) -> Option<Result<String, String>> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::civil(0), (1970, 1, 1));
        assert_eq!(super::civil(20427), (2025, 12, 5));
    }
}
