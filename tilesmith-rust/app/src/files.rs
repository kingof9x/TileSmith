//! Project files (.tilesmith), the autosaved session and the exports.
//! The session is kept in the same TileSmith settings folder as today's app, but in its own file
//! (state-rust.json), so the two apps can be tested side by side without overwriting each other.
use std::path::PathBuf;
use tilesmith_core::Project;

fn now_iso() -> String {
    // seconds since 1970 as an ISO date (UTC), without a date library
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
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

/// TileSmith's add-ons folder (ffmpeg, the NDI® runtime, Spout), the same one today's app uses
pub fn addon_dir() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("addons"))
}

/// was the LED build running when TileSmith closed (it then starts again, like today's app)
pub fn build_on() -> bool {
    settings_dir().and_then(|d| std::fs::read_to_string(d.join("build-on.txt")).ok()).is_some_and(|t| t.trim() == "1")
}

pub fn set_build_on(on: bool) {
    if let Some(d) = settings_dir() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("build-on.txt"), if on { "1" } else { "0" });
    }
}

pub(crate) fn settings_dir() -> Option<PathBuf> {
    let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
    if cfg!(windows) {
        home("APPDATA").map(|p| p.join("TileSmith"))
    } else if cfg!(target_os = "macos") {
        home("HOME").map(|p| p.join("Library/Application Support/TileSmith"))
    } else if cfg!(target_os = "android") {
        None
    } else {
        home("XDG_CONFIG_HOME")
            .or_else(|| home("HOME").map(|p| p.join(".config")))
            .map(|p| p.join("TileSmith"))
    }
}

/// draw the window with the graphics card (on unless gpu-rust.txt in the settings folder says "off")
pub fn gpu_on() -> bool {
    settings_dir()
        .and_then(|d| std::fs::read_to_string(d.join("gpu-rust.txt")).ok())
        .is_none_or(|t| t.trim() != "off")
}

pub fn gpu_set(on: bool) {
    let Some(d) = settings_dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join("gpu-rust.txt"), if on { "on" } else { "off" });
}

/// your own tile models: tiles.json in the settings folder
pub fn ut_load() -> tilesmith_core::ut::Ut {
    settings_dir()
        .and_then(|d| std::fs::read_to_string(d.join("tiles.json")).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.as_object().map(tilesmith_core::ut::from_json))
        .unwrap_or_default()
}
pub fn ut_store(ut: &tilesmith_core::ut::Ut) {
    let Some(d) = settings_dir() else { return };
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(
        d.join("tiles.json"),
        serde_json::Value::Object(tilesmith_core::ut::to_json(ut)).to_string(),
    );
}

/// the receiving card file library: one JSON file per receiving card file in <settings>/rcfg
pub fn rc_load() -> Vec<tilesmith_core::rc::RcFile> {
    let Some(d) = settings_dir().map(|d| d.join("rcfg")) else {
        return vec![];
    };
    let mut v = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let path = e.path();
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        if path.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        if let Some(r) = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .and_then(|x: serde_json::Value| tilesmith_core::rc::RcFile::from_json(&id, &x))
        {
            v.push(r);
        }
    }
    v.sort_by(|a, b| a.added.cmp(&b.added).then(a.id.cmp(&b.id)));
    v
}
pub fn rc_store(r: &tilesmith_core::rc::RcFile) -> Result<(), String> {
    let d = settings_dir().ok_or("no settings folder")?.join("rcfg");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(format!("{}.json", r.id)), r.to_json().to_string())
        .map_err(|e| e.to_string())
}
pub fn rc_remove(id: &str) {
    if let Some(d) = settings_dir() {
        let _ = std::fs::remove_file(d.join("rcfg").join(format!("{id}.json")));
    }
}
/// Add file…: a receiving card file picked by the user (name and bytes)
#[cfg(not(target_os = "android"))]
pub fn rc_pick() -> Option<Result<(String, Vec<u8>), String>> {
    let f = rfd::FileDialog::new()
        .add_filter("NovaStar receiving card file", &["rcfg", "rcfgx"])
        .pick_file()?;
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        std::fs::read(&f)
            .map(|b| (name, b))
            .map_err(|e| format!("Could not read the file: {e}")),
    )
}
#[cfg(target_os = "android")]
pub fn rc_pick() -> Option<Result<(String, Vec<u8>), String>> {
    None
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
    format!(
        "{}{}{}-{}{}",
        &i[0..4],
        &i[5..7],
        &i[8..10],
        &i[11..13],
        &i[14..16]
    )
}

#[cfg(not(target_os = "android"))]
pub fn open() -> Option<Result<(Project, String), String>> {
    let f = rfd::FileDialog::new()
        .add_filter("TileSmith project", &["tilesmith", "json"])
        .pick_file()?;
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        std::fs::read_to_string(&f)
            .map_err(|e| format!("Could not read {name}: {e}"))
            .and_then(|t| Project::from_json(&t).map_err(|e| format!("{name} is {e}")))
            .map(|p| (p, name)),
    )
}

#[cfg(not(target_os = "android"))]
pub fn save(p: &Project) -> Option<Result<String, String>> {
    let f = rfd::FileDialog::new()
        .add_filter("TileSmith project", &["tilesmith"])
        .set_file_name(format!("TileSmith-project-{}.tilesmith", stamp()))
        .save_file()?;
    Some(
        std::fs::write(&f, p.to_json(&now_iso()))
            .map(|_| format!("Saved {}", f.display()))
            .map_err(|e| format!("Could not save the project: {e}")),
    )
}

#[cfg(not(target_os = "android"))]
pub fn export_png(p: &Project) -> Option<Result<String, String>> {
    let c = p.canvas();
    let f = rfd::FileDialog::new()
        .add_filter("PNG picture", &["png"])
        .set_file_name(format!("TileSmith-{}x{}-{}.png", c.cw, c.ch, &stamp()[..8]))
        .save_file()?;
    let pm = tilesmith_render::render(c, &p.s, p.ac);
    Some(
        pm.save_png(&f)
            .map(|_| format!("Saved {}", f.display()))
            .map_err(|e| format!("Could not save the picture: {e}")),
    )
}

/// asks for a picture and returns it as a PNG data: URL no bigger than max × max (the pattern and logo uploads)
#[cfg(not(target_os = "android"))]
pub fn pick_image(max: u32) -> Option<Result<String, String>> {
    let f = rfd::FileDialog::new()
        .add_filter("Picture", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
        .pick_file()?;
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        std::fs::read(&f)
            .map_err(|e| format!("Could not read {name}: {e}"))
            .and_then(|b| {
                tilesmith_render::img::file_data_url(&b, max).map_err(|e| format!("{name} is {e}"))
            }),
    )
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

/// pdfLetter(): US Letter paper in the Americas' Letter countries, A4 elsewhere (from the system language)
pub fn letter() -> bool {
    let l = sys_locale::get_locale().unwrap_or_else(|| "en-US".into());
    let reg = l
        .rsplit(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    l.contains(['-', '_'])
        && [
            "US", "CA", "MX", "PH", "CL", "CO", "VE", "GT", "CR", "PA", "DO", "PR",
        ]
        .contains(&reg.as_str())
}

/// Export PDF: the full raster of every canvas and the spec sheet
#[cfg(not(target_os = "android"))]
pub fn export_pdf(p: &Project) -> Option<Result<String, String>> {
    let now = chrono::Local::now();
    let c = p.canvas();
    let name = format!("TileSmith-{}x{}-{}.pdf", c.cw, c.ch, now.format("%Y%m%d"));
    let f = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(&name)
        .save_file()?;
    let stamp = now.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string();
    Some(
        match tilesmith_render::pdf::export_pdf(p, letter(), &stamp) {
            Ok((b, n)) => {
                let fname = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                std::fs::write(&f, b)
                    .map(|_| format!("Saved {fname} ({n} page{}).", if n == 1 { "" } else { "s" }))
                    .map_err(|e| format!("Could not save the PDF: {e}"))
            }
            Err(e) => Err(format!("Could not build the PDF: {e}")),
        },
    )
}

#[cfg(target_os = "android")]
pub fn export_pdf(_: &Project) -> Option<Result<String, String>> {
    None
}

/// Print labels: the label sheets as a PDF sized like the sheet
#[cfg(not(target_os = "android"))]
pub fn export_labels(p: &Project) -> Option<Result<String, String>> {
    let f = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name("tilesmith-cable-labels.pdf")
        .save_file()?;
    let (b, n) = tilesmith_render::pdf::labels_pdf(p);
    let fname = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        std::fs::write(&f, b)
            .map(|_| {
                format!(
                    "Saved {fname} ({n} page{}). Print it at 100% (actual size).",
                    if n == 1 { "" } else { "s" }
                )
            })
            .map_err(|e| format!("Could not save the labels: {e}")),
    )
}

#[cfg(target_os = "android")]
pub fn export_labels(_: &Project) -> Option<Result<String, String>> {
    None
}

#[cfg(not(target_os = "android"))]
fn save_pdf(
    name: &str,
    what: &str,
    f: impl FnOnce() -> Result<(Vec<u8>, usize), String>,
) -> Option<Result<String, String>> {
    let path = rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(name)
        .save_file()?;
    Some(match f() {
        Ok((b, n)) => {
            let fname = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            std::fs::write(&path, b)
                .map(|_| format!("Saved {fname} ({n} page{}).", if n == 1 { "" } else { "s" }))
                .map_err(|e| format!("Could not save the {what}: {e}"))
        }
        Err(e) => Err(format!("Could not build the PDF: {e}")),
    })
}

/// Export binder: the show binder PDF
#[cfg(not(target_os = "android"))]
pub fn export_binder(p: &Project) -> Option<Result<String, String>> {
    let now = chrono::Local::now();
    let name = tilesmith_render::binder::binder_name(p, &now.format("%Y%m%d").to_string());
    let stamp = now.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string();
    save_pdf(&name, "binder", || {
        tilesmith_render::binder::export_binder(p, letter(), &stamp)
    })
}

/// Save cabinet ID sheet
#[cfg(not(target_os = "android"))]
pub fn export_cid(p: &Project) -> Option<Result<String, String>> {
    let now = chrono::Local::now();
    let name = tilesmith_render::binder::binder_name(p, &now.format("%Y%m%d").to_string())
        .replace("-binder-", "-cabinet-ids-");
    save_pdf(&name, "sheet", || {
        Ok(tilesmith_render::binder::cid_pdf(p, letter()))
    })
}

#[cfg(target_os = "android")]
pub fn export_binder(_: &Project) -> Option<Result<String, String>> {
    None
}
#[cfg(target_os = "android")]
pub fn export_cid(_: &Project) -> Option<Result<String, String>> {
    None
}

/// Export processor config (experimental): the wiring sheet, NovaStar .scr files and receiving card files in a .zip
#[cfg(not(target_os = "android"))]
pub fn export_config(p: &Project) -> Option<Result<String, String>> {
    use chrono::{Datelike, Timelike};
    let c = match tilesmith_core::proccfg::config_files(p) {
        Ok(c) => c,
        Err(e) => return Some(Err(e.to_string())),
    };
    let path = rfd::FileDialog::new()
        .add_filter("Zip file", &["zip"])
        .set_file_name(&c.name)
        .save_file()?;
    let n = chrono::Local::now();
    let dt = (
        (((n.year() - 1980) << 9) as u32 | n.month() << 5 | n.day()) as u16,
        (n.hour() << 11 | n.minute() << 5 | n.second() >> 1) as u16,
    );
    let fname = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(
        std::fs::write(&path, tilesmith_core::proccfg::zip_store(&c.files, dt))
            .map(|_| {
                format!(
                    "Saved {fname}{}. Experimental: check everything on the processor.",
                    if c.sum.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", c.sum.join("; "))
                    }
                )
            })
            .map_err(|e| format!("Could not save the config file: {e}")),
    )
}
#[cfg(target_os = "android")]
pub fn export_config(_: &Project) -> Option<Result<String, String>> {
    None
}

/// Export layers: one layered SVG or PSD per canvas
#[cfg(not(target_os = "android"))]
pub fn export_layers(p: &Project) -> Option<Result<String, String>> {
    use tilesmith_render::layers::{lyr_keys, lyr_name_file, lyr_psd, lyr_svg};
    let keys = lyr_keys(p);
    if keys.is_empty() {
        return Some(Err("Pick at least one layer.".into()));
    }
    let fmt = if p.get_s("lyrFmt") == "psd" {
        "psd"
    } else {
        "svg"
    };
    let grp = match p.get_s("lyrGrp").as_str() {
        "" => "A".to_string(),
        g => g.to_string(),
    };
    let mut saved = None;
    for ci in 0..p.cvs.len() {
        let f = rfd::FileDialog::new()
            .add_filter(
                if fmt == "psd" {
                    "Photoshop file"
                } else {
                    "SVG picture"
                },
                &[fmt],
            )
            .set_file_name(lyr_name_file(p, ci, fmt))
            .save_file()?;
        let b = if fmt == "psd" {
            lyr_psd(p, ci, &keys, &grp)
        } else {
            lyr_svg(p, ci, &keys, &grp)
        };
        if let Err(e) = std::fs::write(&f, b) {
            return Some(Err(format!("Could not build the layered file: {e}")));
        }
        saved = Some(Ok(if fmt == "psd" {
            "Saved the layered PSD.".to_string()
        } else {
            "Saved the layered SVG.".to_string()
        }));
    }
    saved
}

#[cfg(target_os = "android")]
pub fn export_layers(_: &Project) -> Option<Result<String, String>> {
    None
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// exportRes(): a Resolume Arena Advanced Output preset for every canvas. It goes straight into Resolume's presets
/// folder in Documents when that folder exists, otherwise the user picks where to save it.
#[cfg(not(target_os = "android"))]
pub fn export_resolume(p: &Project, per_tile: bool) -> Option<Result<String, String>> {
    let id0 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let dir = home()
        .map(|h| {
            h.join("Documents")
                .join("Resolume Arena")
                .join("Presets")
                .join("Advanced Output")
        })
        .filter(|d| d.is_dir());
    let mut msg = None;
    for ci in 0..p.cvs.len() {
        let (xml, fname) = (
            tilesmith_core::export::resolume_xml(p, ci, per_tile, id0),
            tilesmith_core::export::resolume_name(p, ci),
        );
        let m = if let Some(d) = &dir {
            let f = d.join(&fname);
            std::fs::write(&f, xml).map(|_| format!("Saved to your Resolume presets: {}. In Arena open Output > Advanced Output and pick it from the preset list, then assign the screen to your real output.", f.display()))
        } else {
            let Some(f) = rfd::FileDialog::new()
                .add_filter("Resolume preset", &["xml"])
                .set_file_name(&fname)
                .save_file()
            else {
                continue;
            };
            let n = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            std::fs::write(&f, xml).map(|_| format!("Saved {n}. Copy it to Documents/Resolume Arena/Presets/Advanced Output, pick it in Arena's Advanced Output preset list, then assign the screen to your real output."))
        };
        match m {
            Ok(t) => msg = Some(Ok(t)),
            Err(e) => return Some(Err(format!("Could not save {fname}: {e}"))),
        }
    }
    msg
}

#[cfg(target_os = "android")]
pub fn export_resolume(_: &Project, _: bool) -> Option<Result<String, String>> {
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

/// tilesmith-rust.log in the settings folder: what the app picked for drawing and how fast frames come, for tracing
/// performance problems and crashes.
pub fn log(line: &str) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    static F: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    let t = T0
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64();
    let f = F.get_or_init(|| {
        // every start is added to the end, so a start that crashed stays in the log; when the log passes 300 KB the
        // older half is dropped
        let f = settings_dir().and_then(|d| {
            let _ = std::fs::create_dir_all(&d);
            let p = d.join("tilesmith-rust.log");
            if let Ok(old) = std::fs::read(&p) {
                if old.len() > 300_000 {
                    let _ = std::fs::write(&p, &old[old.len() - 150_000..]);
                }
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .ok()?;
            let _ = writeln!(
                f,
                "\n===== start {} =====",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
            );
            Some(f)
        });
        Mutex::new(f)
    });
    if let Ok(mut g) = f.lock() {
        if let Some(f) = g.as_mut() {
            let _ = writeln!(f, "{t:9.3}  {line}");
        }
    }
}

/// where the log is, for the panel
pub fn log_path() -> String {
    settings_dir()
        .map(|d| d.join("tilesmith-rust.log").display().to_string())
        .unwrap_or_default()
}

/// the file that keeps the way that worked; renamed when the ways change, so every computer tries the first one again
const GPU_WAY: &str = "gpu-way-4.txt";
const GPU_START: &str = "gpu-start-4.txt";

/// gpu-start.txt holds the way of starting with the graphics card being tried (0 the fast card with 4K textures, 1 the
/// system's default card with 4K textures, 2 Slint's defaults). Still there at the next start, that way crashed or
/// closed itself early, and the next way is tried; 3 means the CPU. gpu-way.txt keeps the way that worked.
pub fn gpu_way() -> u8 {
    let Some(d) = settings_dir() else { return 0 };
    let rd = |f: &str| {
        std::fs::read_to_string(d.join(f))
            .ok()
            .and_then(|t| t.trim().parse::<u8>().ok())
    };
    if let Some(w) = rd(GPU_START) {
        log(&format!(
            "the last start, with the graphics card way {w}, closed before running 5 s"
        ));
        let _ = std::fs::remove_file(d.join(GPU_START));
        let n = (w + 1).min(3);
        let _ = std::fs::write(d.join(GPU_WAY), n.to_string());
        return n;
    }
    rd(GPU_WAY).unwrap_or(0).min(3)
}

/// starting with way `w` (None: the start worked)
pub fn gpu_trial(w: Option<u8>) {
    let Some(d) = settings_dir() else { return };
    let p = d.join(GPU_START);
    match w {
        Some(w) => {
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(p, w.to_string());
        }
        None => {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// turning the setting on again starts over with the fast card
pub fn gpu_way_reset() {
    if let Some(d) = settings_dir() {
        let _ = std::fs::remove_file(d.join(GPU_WAY));
        let _ = std::fs::remove_file(d.join(GPU_START));
    }
}
