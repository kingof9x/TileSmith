//! The Info window (about, credits and licences, Updates, Add-ons, Preferences), the 📖 Manual button, links and
//! e-mail, and the small notices at start (a newer version, a missing add-on). Ported from today's app (showAbout,
//! checkUpdates, updInstall, addonUI, addonNote, openManual). Report a bug is in bug.rs.
//!
//! Nothing is downloaded or installed unless the user clicks: Check for updates only asks GitHub which release is the
//! latest, and the add-ons come from their makers when their button is pressed.
use crate::files;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::PathBuf;

pub const EMAIL: &str = "tilesmithapp@gmail.com";
pub const UPD_PAGE: &str = "https://github.com/kingof9x/TileSmith/releases/latest";
#[cfg(not(target_os = "android"))]
const UPD_API: &str = "https://api.github.com/repos/kingof9x/TileSmith/releases/latest";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------- preferences: kept for the app, not in project files (prefs-rust.json in the settings folder)

/// the Preferences and the Updates / Add-ons check boxes, saved apart from the project so opening a project file does
/// not change them
#[derive(Clone, Debug, PartialEq)]
pub struct Prefs {
    /// check GitHub for a newer release when TileSmith starts (at most once a day)
    pub upd_auto: bool,
    /// say at start when the NDI® Runtime or ffmpeg is missing
    pub addon_ask: bool,
    /// UI font: "JetBrains Mono", "OpenDyslexic" or "Current" (Barlow)
    pub font: String,
    /// when the last update check ran (ms since 1970)
    pub upd_last: f64,
    /// the language ("" = the system's, the first time)
    pub lang: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { upd_auto: true, addon_ask: true, font: "JetBrains Mono".into(), upd_last: 0.0, lang: String::new() }
    }
}

thread_local! {
    static PREFS: RefCell<Option<Prefs>> = const { RefCell::new(None) };
}

fn prefs_file() -> Option<PathBuf> {
    files::settings_dir().map(|d| d.join("prefs-rust.json"))
}

pub fn prefs() -> Prefs {
    PREFS.with(|p| {
        p.borrow_mut()
            .get_or_insert_with(|| {
                let v: Value = prefs_file()
                    .and_then(|f| std::fs::read_to_string(f).ok())
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or(json!({}));
                let d = Prefs::default();
                Prefs {
                    upd_auto: v["updAuto"].as_bool().unwrap_or(d.upd_auto),
                    addon_ask: v["addonAsk"].as_bool().unwrap_or(d.addon_ask),
                    font: v["font"].as_str().filter(|f| FONTS.iter().any(|x| x.0 == *f)).unwrap_or(&d.font).to_string(),
                    upd_last: v["updLast"].as_f64().unwrap_or(0.0),
                    lang: v["lang"].as_str().unwrap_or("").to_string(),
                }
            })
            .clone()
    })
}

pub fn set_prefs(n: Prefs) {
    if let Some(f) = prefs_file() {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = std::fs::write(
            &f,
            json!({"updAuto": n.upd_auto, "addonAsk": n.addon_ask, "font": n.font, "updLast": n.upd_last, "lang": n.lang}).to_string(),
        );
    }
    PREFS.with(|p| *p.borrow_mut() = Some(n));
}

/// the UI fonts: the setting, its name in the list, the font family the window uses (Barlow when installed, else
/// the system's own)
pub const FONTS: [(&str, &str, &str); 3] = [
    ("JetBrains Mono", "JetBrains Mono (default)", "JetBrains Mono"),
    ("OpenDyslexic", "OpenDyslexic", "OpenDyslexic"),
    ("Current", "Current (Barlow)", "Barlow"),
];

pub fn font_family(f: &str) -> &'static str {
    FONTS.iter().find(|x| x.0 == f).map(|x| x.2).unwrap_or("JetBrains Mono")
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

// ---------- links

/// opens a web address or mailto: link in the system's browser or mail program, never inside TileSmith
pub fn open_url(u: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", u])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(u).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    let _ = std::process::Command::new("xdg-open").arg(u).spawn();
    #[cfg(target_os = "android")]
    let _ = crate::android::open_url(u);
}

/// opens a file with the program the system uses for it (a licence text)
pub fn open_path(p: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").arg(p).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    #[cfg(target_os = "android")]
    let _ = p;
}

/// percent-encodes text for a mailto: link or URL query
pub fn enc(t: &str) -> String {
    let mut o = String::new();
    for b in t.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// opens the user's mail program with a new message to TileSmith
pub fn open_mail(subject: &str, body: &str) {
    open_url(&format!("mailto:{EMAIL}?subject={}&body={}", enc(subject), enc(body)));
}

/// the 📖 Manual button: the manual of the latest release (Spanish and Portuguese where that is the language)
pub fn manual_url(phone: bool, lang: &str) -> String {
    let l = if ["es", "pt-BR"].contains(&lang) { format!("-{lang}") } else { String::new() };
    format!(
        "https://github.com/kingof9x/TileSmith/releases/latest/download/TileSmith-{}.pdf",
        if phone { "Mobile-Manual".to_string() } else { format!("Manual{l}") }
    )
}

/// View NDI® license notices: the licence file next to the NDI® runtime TileSmith uses, else NDI's web page
#[cfg(not(target_os = "android"))]
pub fn ndi_licence() {
    let url = "https://ndi.link/ndisdk_license";
    if let Some((f, _)) = crate::feed::ndi::find() {
        if let Some(d) = f.parent().filter(|d| !d.as_os_str().is_empty()) {
            if let Some(l) = licence_in(d, &["txt", "rtf", "md", "pdf"]) {
                open_path(&l);
                return;
            }
        }
    }
    open_url(url);
}

/// View Spout / Syphon licences: the licence texts that ship with TileSmith, else the SDK's licence on GitHub
#[cfg(not(target_os = "android"))]
pub fn sh_licence() {
    let web = if cfg!(target_os = "macos") {
        "https://github.com/Syphon/Syphon-Framework/blob/master/License.txt"
    } else {
        "https://github.com/leadedge/Spout2/blob/master/SPOUTSDK/licence.txt"
    };
    let sub = if cfg!(target_os = "macos") { "syphon" } else { "spout" };
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        let mut dirs = vec![d.join(sub), d.join("../Resources").join(sub)];
        if let Some(a) = files::addon_dir() {
            dirs.push(a.join(sub));
        }
        for d in dirs {
            if let Some(l) = licence_in(&d, &["txt", "md"]) {
                open_path(&l);
                return;
            }
        }
    }
    open_url(web);
}

#[cfg(not(target_os = "android"))]
fn licence_in(d: &std::path::Path, ext: &[&str]) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            (n.contains("licen")) && ext.iter().any(|x| n.ends_with(&format!(".{x}")))
        })
        .collect();
    v.sort();
    v.into_iter().next()
}

// ---------- updates

/// a version like "v3.10.2" as major, minor, patch
fn ver_parts(v: &str) -> [i64; 3] {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut o = [0; 3];
    for (i, p) in v.split('.').take(3).enumerate() {
        let d: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
        o[i] = d.parse().unwrap_or(0);
    }
    o
}

/// true if version a is newer than b, comparing major, minor and patch as numbers
pub fn ver_newer(a: &str, b: &str) -> bool {
    ver_parts(a) > ver_parts(b)
}

pub fn tag_v(t: &str) -> String {
    format!("v{}", t.trim_start_matches(['v', 'V']))
}

/// a release file: name, download address, SHA-256 digest GitHub lists for it ("sha256:…" or "")
#[derive(Clone, Debug, Default)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub digest: String,
}

/// the latest release on GitHub
#[derive(Clone, Debug, Default)]
pub struct Rel {
    pub tag: String,
    pub page: String,
    /// the file for this computer, or the release page
    pub url: String,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug)]
pub enum Upd {
    Checking,
    Err(String),
    None,
    Rel(Rel),
}

/// the release file for this computer (the names the release workflow uploads), or None for the release page
pub fn asset_name() -> Option<&'static str> {
    if cfg!(target_os = "android") {
        Some("TileSmith-android.apk")
    } else if cfg!(windows) {
        Some(if win_installed() { "TileSmith-windows-setup.exe" } else { "TileSmith-windows-portable.exe" })
    } else if cfg!(target_os = "macos") {
        Some("TileSmith-mac-universal.dmg")
    } else if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        Some("TileSmith-linux-x64.AppImage")
    } else {
        None
    }
}

/// Windows: TileSmith was installed by the setup (it runs from Program Files or the user's Programs folder), not
/// the portable file
fn win_installed() -> bool {
    let Ok(e) = std::env::current_exe() else { return false };
    let e = e.to_string_lossy().to_lowercase();
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .chain(std::env::var("LOCALAPPDATA").ok().map(|l| format!("{l}\\Programs")))
        .any(|d| !d.is_empty() && e.starts_with(&d.to_lowercase()))
}

pub fn parse_rel(j: &Value) -> Rel {
    let assets: Vec<Asset> = j["assets"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| Asset {
                    name: x["name"].as_str().unwrap_or("").into(),
                    url: x["browser_download_url"].as_str().unwrap_or("").into(),
                    digest: x["digest"].as_str().unwrap_or("").into(),
                })
                .collect()
        })
        .unwrap_or_default();
    let page = j["html_url"].as_str().unwrap_or(UPD_PAGE).to_string();
    let want = asset_name();
    let pick = want.and_then(|w| {
        assets.iter().find(|a| a.name == w).or_else(|| {
            (w == "TileSmith-windows-setup.exe")
                .then(|| assets.iter().find(|a| a.name == "TileSmith-windows-portable.exe"))
                .flatten()
        })
    });
    Rel { tag: j["tag_name"].as_str().unwrap_or("").into(), url: pick.map(|a| a.url.clone()).unwrap_or(page.clone()), page, assets }
}

#[cfg(not(target_os = "android"))]
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(60))
        .try_proxy_from_env(true)
        .user_agent("TileSmith")
        .build()
}

/// asks GitHub (no sign-in) for the latest release. Runs off the window's thread.
#[cfg(not(target_os = "android"))]
pub fn fetch() -> Upd {
    match agent().get(UPD_API).set("Accept", "application/vnd.github+json").call() {
        Ok(r) => match r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(j) => Upd::Rel(parse_rel(&j)),
            None => Upd::Err("GitHub sent something TileSmith could not read".into()),
        },
        Err(ureq::Error::Status(404, _)) => Upd::None,
        Err(e) => Upd::Err(e.to_string()),
    }
}
#[cfg(target_os = "android")]
pub fn fetch() -> Upd {
    Upd::Err("not on phones yet".into())
}

/// the Updates text in the Info window and the label of its button ("" = no button)
pub fn upd_text(u: &Upd) -> (String, String) {
    match u {
        Upd::Checking => ("Checking GitHub for the latest release…".into(), String::new()),
        Upd::Err(_) => ("Could not reach GitHub. Check the internet connection and try again.".into(), String::new()),
        Upd::None => ("No release found on GitHub yet.".into(), String::new()),
        Upd::Rel(r) => {
            let tag = tag_v(&r.tag);
            if !ver_newer(&r.tag, VERSION) {
                (format!("You have the latest version ({tag})."), String::new())
            } else {
                (
                    format!("TileSmith {tag} is available. You have v{VERSION}."),
                    if plan(r).is_some() { format!("Update now ({tag})") } else { format!("Download {tag}") },
                )
            }
        }
    }
}

/// how Update now installs the new version here, or None to open the download in the browser instead.
/// Windows installed: the new setup runs silently and starts TileSmith again. Windows portable and Linux AppImage:
/// the new file replaces the old one once TileSmith has closed. Mac: the new TileSmith.app from the .dmg replaces the
/// old one; when the app folder is not writable (installed by the .pkg as an administrator) the .pkg opens in Apple's
/// Installer instead.
#[derive(Clone, Debug)]
pub struct Plan {
    pub mode: &'static str,
    pub asset: Asset,
}

pub fn plan(r: &Rel) -> Option<Plan> {
    if cfg!(target_os = "android") {
        return None;
    }
    let has = |n: &str| r.assets.iter().find(|a| a.name == n).cloned();
    let (mode, a) = if cfg!(windows) {
        if win_installed() {
            ("win-setup", has("TileSmith-windows-setup.exe"))
        } else {
            ("win-portable", has("TileSmith-windows-portable.exe"))
        }
    } else if cfg!(target_os = "macos") {
        let app = mac_app()?;
        if writable(&app) {
            ("mac-app", has("TileSmith-mac-universal.dmg"))
        } else {
            ("mac-pkg", has("TileSmith-mac-universal.pkg"))
        }
    } else if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
        ("appimage", has("TileSmith-linux-x64.AppImage"))
    } else {
        return None;
    };
    a.map(|asset| Plan { mode, asset })
}

/// the running TileSmith.app on a Mac
fn mac_app() -> Option<PathBuf> {
    let e = std::env::current_exe().ok()?;
    let s = e.to_string_lossy();
    let i = s.find(".app/Contents/MacOS/")?;
    Some(PathBuf::from(&s[..i + 4]))
}

/// may TileSmith replace the app and its folder (no administrator rights needed)
fn writable(app: &std::path::Path) -> bool {
    let probe = |d: &std::path::Path| {
        let f = d.join(format!(".tilesmith-w-{}", std::process::id()));
        let ok = std::fs::write(&f, b"").is_ok();
        let _ = std::fs::remove_file(&f);
        ok
    };
    probe(app) && app.parent().is_some_and(probe)
}

/// downloads url to file, following redirects; prog gets the fraction done (or -1 when the size is not known)
#[cfg(not(target_os = "android"))]
pub fn download(url: &str, file: &std::path::Path, prog: &dyn Fn(f64)) -> Result<(), String> {
    use std::io::{Read, Write};
    let r = agent().get(url).call().map_err(|e| match e {
        ureq::Error::Status(c, _) => format!("HTTP {c}"),
        e => e.to_string(),
    })?;
    let tot: f64 = r.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let mut rd = r.into_reader();
    let mut out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let (mut got, mut buf, mut last) = (0.0, vec![0u8; 1 << 16], -1.0);
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as f64;
        let f = if tot > 0.0 { (got / tot * 100.0).floor() / 100.0 } else { -1.0 };
        if f != last || tot <= 0.0 && got as u64 % (1 << 22) < n as u64 {
            last = f;
            prog(f);
        }
    }
    out.flush().map_err(|e| e.to_string())
}

#[cfg(not(target_os = "android"))]
fn sha256(f: &std::path::Path) -> Result<String, String> {
    use sha2::Digest;
    use std::io::Read;
    let mut h = sha2::Sha256::new();
    let mut rd = std::fs::File::open(f).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn sq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(windows)]
fn psq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Update now: downloads the new version into a temporary folder (say() reports progress), checks its SHA-256
/// against the digest GitHub publishes (nothing runs on a mismatch), then starts the job that installs it once
/// TileSmith has closed. Returns Ok when TileSmith should now close. Runs off the window's thread.
#[cfg(not(target_os = "android"))]
pub fn install(r: &Rel, say: &dyn Fn(String)) -> Result<(), String> {
    let p = plan(r).ok_or("no update file for this computer")?;
    let tag = tag_v(&r.tag);
    let dir = std::env::temp_dir().join(format!("tilesmith-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&p.asset.name);
    say(format!("Downloading TileSmith {tag}…"));
    download(&p.asset.url, &file, &|f| {
        say(if f < 0.0 { format!("Downloading TileSmith {tag}…") } else { format!("Downloading TileSmith {tag}… {}%", (f * 100.0).round()) })
    })?;
    // GitHub lists a SHA-256 for every release file. The download must match it before it is run, so a file damaged
    // or swapped on the way is never installed. Older releases without a digest are installed as before.
    if let Some(want) = p.asset.digest.strip_prefix("sha256:") {
        if sha256(&file)? != want.to_lowercase() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err("the download does not match the file GitHub published (SHA-256 differs). Nothing was installed; try again.".into());
        }
    }
    say(format!("Installing TileSmith {tag}. TileSmith closes now and opens again when it is done."));
    let pid = std::process::id().to_string();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let f = file.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let x = exe.to_string_lossy().to_string();
        let script = if p.mode == "win-setup" {
            let log = dir.join("update.log").to_string_lossy().to_string();
            format!(
                "$L={};try{{Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue}}catch{{}};for($i=0;$i -lt 60 -and (Get-Process -ErrorAction SilentlyContinue|?{{$_.Path -eq {}}});$i++){{Start-Sleep 1}};Add-Content $L ('closed '+(Get-Date));try{{$r=Start-Process -FilePath {} -ArgumentList '/S','--force-run' -Wait -PassThru;Add-Content $L ('setup exit '+$r.ExitCode)}}catch{{Add-Content $L ('setup failed '+$_)}}",
                psq(&log), psq(&x), psq(&f)
            )
        } else {
            format!(
                "try{{Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue}}catch{{}};for($i=0;$i -lt 20;$i++){{try{{Copy-Item -Force {} {};break}}catch{{Start-Sleep 1}}}};Start-Process -FilePath {}",
                psq(&f), psq(&x), psq(&x)
            )
        };
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(0x0800_0000 | 0x0000_0008) // CREATE_NO_WINDOW | DETACHED_PROCESS
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(unix)]
    {
        let sh = dir.join("update.sh");
        let body = match p.mode {
            "mac-app" => {
                let app = mac_app().ok_or("TileSmith.app not found")?.to_string_lossy().to_string();
                let new = format!("{app}.new");
                format!(
                    "#!/bin/sh\nwhile kill -0 \"$1\" 2>/dev/null; do sleep 0.5; done\nM=$(mktemp -d)\nhdiutil attach -nobrowse -quiet -mountpoint \"$M\" {} || {{ open {}; exit 1; }}\nrm -rf {}\nditto \"$M/TileSmith.app\" {} && rm -rf {} && mv {} {}\nhdiutil detach -quiet \"$M\"\nxattr -cr {} 2>/dev/null\nopen {}\n",
                    sq(&f), sq(&app), sq(&new), sq(&new), sq(&app), sq(&new), sq(&app), sq(&app), sq(&app)
                )
            }
            "mac-pkg" => format!("#!/bin/sh\nwhile kill -0 \"$1\" 2>/dev/null; do sleep 0.5; done\nopen {}\n", sq(&f)),
            _ => {
                let old = std::env::var("APPIMAGE").map_err(|_| "not an AppImage")?;
                format!(
                    "#!/bin/sh\nwhile kill -0 \"$1\" 2>/dev/null; do sleep 0.5; done\nchmod +x {}\nmv -f {} {} || cp -f {} {}\nchmod +x {}\nnohup {} >/dev/null 2>&1 &\n",
                    sq(&f), sq(&f), sq(&old), sq(&f), sq(&old), sq(&old), sq(&old)
                )
            }
        };
        let _ = exe;
        std::fs::write(&sh, body).map_err(|e| e.to_string())?;
        std::process::Command::new("/bin/sh")
            .arg(&sh)
            .arg(&pid)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------- add-ons: the NDI® Runtime and ffmpeg are made by other companies and are not in TileSmith

#[cfg(not(target_os = "android"))]
pub fn ndi_rt() -> Option<&'static str> {
    if cfg!(windows) {
        Some("https://ndi.link/NDIRedistV6")
    } else if cfg!(target_os = "macos") {
        Some("https://ndi.link/NDIRedistV6Apple")
    } else {
        None
    }
}
pub const NDI_TOOLS: &str = "https://ndi.video/tools/";

/// ffmpeg downloads, tried in order (the first that unpacks and runs wins). gyan.dev "full" has HAP.
#[cfg(not(target_os = "android"))]
pub fn ff_src() -> Vec<(&'static str, &'static str)> {
    if cfg!(windows) {
        vec![
            ("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-full.7z", "gyan.dev"),
            ("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip", "gyan.dev"),
        ]
    } else if cfg!(target_os = "macos") {
        let mut v = vec![];
        if cfg!(target_arch = "aarch64") {
            v.push(("https://www.osxexperts.net/ffmpeg80arm.zip", "osxexperts.net"));
        }
        v.push(("https://evermeet.cx/ffmpeg/getrelease/zip", "evermeet.cx"));
        v
    } else {
        vec![]
    }
}

/// what is there now: the NDI® runtime (and whether it ships next to TileSmith), ffmpeg (and whether it has HAP),
/// Spout / Syphon built in
#[cfg(not(target_os = "android"))]
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub ndi: Option<bool>,
    pub ff: Option<bool>,
    pub sh: bool,
}

#[cfg(not(target_os = "android"))]
pub fn scan() -> Scan {
    Scan {
        ndi: crate::feed::ndi::find().map(|(_, from)| from.contains("next to")),
        ff: crate::video::scan().map(|(_, hap)| hap),
        sh: crate::feed::sh_missing().is_empty() && sh_ok(),
    }
}

#[cfg(not(target_os = "android"))]
fn sh_ok() -> bool {
    #[cfg(windows)]
    return crate::feed::spout::load().is_ok();
    #[cfg(target_os = "macos")]
    return crate::feed::syphon::load().is_ok();
    #[allow(unreachable_code)]
    false
}

/// the NDI® Runtime: Vizrt's own installer, downloaded to a temporary folder and run (Windows: silently, after the
/// administrator prompt; Mac: Apple's Installer opens the .pkg). The temporary folder is deleted afterwards.
#[cfg(not(target_os = "android"))]
pub fn get_ndi(say: &dyn Fn(String)) -> Result<(), String> {
    let url = ndi_rt().ok_or("no NDI® Runtime installer for this system")?;
    let tmp = std::env::temp_dir().join(format!("tilesmith-ndi-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let f = tmp.join(if cfg!(target_os = "macos") { "NDI-Runtime.pkg" } else { "NDI-Runtime.exe" });
    let r = (|| {
        say("Downloading the NDI® Runtime… 0%".into());
        download(url, &f, &|x| {
            if x >= 0.0 {
                say(format!("Downloading the NDI® Runtime… {}%", (x * 100.0).round()))
            }
        })?;
        say("Installing the NDI® Runtime…".into());
        #[cfg(target_os = "macos")]
        std::process::Command::new("/usr/bin/open").arg("-W").arg(&f).status().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let c = format!(
                "Start-Process -FilePath {} -ArgumentList '/verysilent','/norestart' -Verb RunAs -Wait",
                psq(&f.to_string_lossy())
            );
            std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &c])
                .creation_flags(0x0800_0000)
                .status()
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// downloads and unpacks ffmpeg (for video export) into the add-ons folder: tries each source for this computer in
/// turn, unpacks with the system's own tools (or 7-Zip's small 7zr.exe on Windows 10), finds ffmpeg inside and checks
/// it runs
#[cfg(not(target_os = "android"))]
pub fn get_ff(say: &dyn Fn(String)) -> Result<(), String> {
    let x = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let dest = files::addon_dir().ok_or("no add-ons folder")?;
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let mut last = String::new();
    for (i, (url, by)) in ff_src().into_iter().enumerate() {
        let tmp = std::env::temp_dir().join(format!("tilesmith-ff-{}-{i}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let r = (|| -> Result<(), String> {
            std::fs::create_dir_all(tmp.join("x")).map_err(|e| e.to_string())?;
            let arc = tmp.join(if url.ends_with(".7z") { "ffmpeg.7z" } else { "ffmpeg.zip" });
            say(format!("Downloading ffmpeg from {by}…"));
            download(url, &arc, &|f| {
                say(if f < 0.0 { format!("Downloading ffmpeg from {by}…") } else { format!("Downloading ffmpeg from {by}… {}%", (f * 100.0).round()) })
            })?;
            say("Unpacking…".into());
            let un = tmp.join("x");
            if !unpack(&arc, &un) && !(cfg!(windows) && url.ends_with(".7z") && un7z(&arc, &un)) {
                return Err(format!("could not unpack {}", url.rsplit('/').next().unwrap_or(url)));
            }
            let f = find_file(&un, x, 5).ok_or(format!("no {x} in the download"))?;
            let out = dest.join(x);
            std::fs::copy(&f, &out).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
            }
            let ok = crate::video::hide(&mut std::process::Command::new(&out))
                .args(["-hide_banner", "-version"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                let _ = std::fs::remove_file(&out);
                return Err("the downloaded ffmpeg does not run on this computer".into());
            }
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        match r {
            Ok(()) => return Ok(()),
            Err(e) => last = e,
        }
    }
    Err(if last.is_empty() { "no download for this computer".into() } else { last })
}

/// unpacks an archive with the system's own tools (Windows 10+: tar.exe, else PowerShell for .zip; Mac: ditto)
#[cfg(not(target_os = "android"))]
fn unpack(arc: &std::path::Path, dir: &std::path::Path) -> bool {
    use std::process::{Command, Stdio};
    let run = |c: &mut Command| crate::video::hide(c).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if cfg!(target_os = "macos") {
        return run(Command::new("/usr/bin/ditto").arg("-x").arg("-k").arg(arc).arg(dir));
    }
    let tar = PathBuf::from(std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("tar.exe");
    let tar = if cfg!(windows) { tar } else { PathBuf::from("tar") };
    if run(Command::new(&tar).arg("-xf").arg(arc).arg("-C").arg(dir)) {
        return true;
    }
    #[cfg(windows)]
    if arc.extension().is_some_and(|e| e == "zip") {
        let c = format!(
            "Expand-Archive -LiteralPath {} -DestinationPath {} -Force",
            psq(&arc.to_string_lossy()),
            psq(&dir.to_string_lossy())
        );
        return run(Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &c]));
    }
    false
}

/// Windows without 7z support in tar.exe (Windows 10): unpacks .7z with 7-Zip's own small 7zr.exe from 7-zip.org
#[cfg(not(target_os = "android"))]
fn un7z(arc: &std::path::Path, dir: &std::path::Path) -> bool {
    let z = arc.with_file_name("7zr.exe");
    if download("https://www.7-zip.org/a/7zr.exe", &z, &|_| {}).is_err() {
        return false;
    }
    crate::video::hide(&mut std::process::Command::new(&z))
        .arg("x")
        .arg(arc)
        .arg(format!("-o{}", dir.display()))
        .arg("-y")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// searches dir and up to n levels of folders below it for a file called name (the ffmpeg downloads unpack into
/// versioned folders)
#[cfg(not(target_os = "android"))]
fn find_file(dir: &std::path::Path, name: &str, n: i32) -> Option<PathBuf> {
    let es: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    for e in &es {
        if e.file_type().is_ok_and(|t| t.is_file()) && e.file_name() == name {
            return Some(e.path());
        }
    }
    if n > 0 {
        for e in &es {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if let Some(r) = find_file(&e.path(), name, n - 1) {
                    return Some(r);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(ver_newer("v3.10.2", "3.9.9"));
        assert!(!ver_newer("v3.6", "4.0.0-dev"));
        assert!(ver_newer("v4.0.1", "4.0.0-dev"));
        assert!(!ver_newer("4.0.0", "v4.0.0"));
        assert_eq!(tag_v("3.6"), "v3.6");
        assert_eq!(enc("a b&c"), "a%20b%26c");
    }
    #[test]
    fn release() {
        let j = json!({"tag_name":"v3.6","html_url":"https://x/rel","assets":[{"name":"TileSmith-windows-portable.exe","browser_download_url":"https://x/p.exe","digest":"sha256:ab"}]});
        let r = parse_rel(&j);
        assert_eq!(r.tag, "v3.6");
        assert_eq!(r.assets.len(), 1);
        assert_eq!(r.assets[0].digest, "sha256:ab");
    }
}
