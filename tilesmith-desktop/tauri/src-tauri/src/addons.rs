// Info › Add-ons: what is installed (NDI® Runtime, ffmpeg), downloading ffmpeg into TileSmith's add-ons folder (the
// same folder the Electron build uses) and running NDI's own Runtime installer. Replaces the page's Node.js code
// (https, fs, child_process). Progress goes to the page as "ts-addon" events with the text to show.
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Serialize)]
pub struct Scan {
    ndi: Option<String>,
    ff: Option<crate::ff::Found>,
    dir: String,
    arch: &'static str,
}

#[tauri::command]
pub async fn addon_scan(app: AppHandle) -> Scan {
    let res = app.path().resource_dir().ok();
    let ndi = crate::ndi::candidates(res).into_iter().find(|(f, _)| f.exists()).map(|(_, from)| from.to_string());
    let ff = crate::ff::ff_find(app.clone(), String::new()).await;
    Scan { ndi, ff, dir: crate::ff::addon_dir().to_string_lossy().into(), arch: if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" } }
}

fn say(app: &AppHandle, t: String) {
    let _ = app.emit_to("main", "ts-addon", t);
}

// a fresh temporary folder, deleted when dropped
struct Tmp(PathBuf);
impl Tmp {
    fn new(kind: &str) -> Result<Tmp, String> {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = std::env::temp_dir().join(format!("tilesmith-{kind}-{}-{t}", std::process::id()));
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        Ok(Tmp(p))
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn hide(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

// true when NO_PROXY says to reach url's host directly (ureq reads HTTPS_PROXY but not NO_PROXY)
fn no_proxy(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or("").split(['/', ':', '?']).next().unwrap_or("").to_lowercase();
    let list = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")).unwrap_or_default();
    list.split(',').map(|e| e.trim().trim_start_matches('.').to_lowercase()).filter(|e| !e.is_empty()).any(|e| e == "*" || host == e || host.ends_with(&format!(".{e}")))
}

// downloads url to file (following redirects), calling prog with the fraction done (or -1 when the size is unknown)
pub fn get(url: &str, file: &Path, prog: &dyn Fn(f64)) -> Result<(), String> {
    // the system's own TLS (SChannel on Windows, Secure Transport on Mac), so the system's certificates apply
    let tls = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .try_proxy_from_env(!no_proxy(url))
        .redirects(8)
        .timeout_connect(std::time::Duration::from_secs(60))
        .timeout_read(std::time::Duration::from_secs(60))
        .user_agent("TileSmith")
        .build();
    let r = agent.get(url).call().map_err(|e| match e {
        ureq::Error::Status(c, _) => format!("HTTP {c}"),
        e => e.to_string(),
    })?;
    let tot: f64 = r.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let mut rd = r.into_reader();
    let mut out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let (mut got, mut b, mut last) = (0f64, vec![0u8; 1 << 16], std::time::Instant::now());
    loop {
        let n = rd.read(&mut b).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&b[..n]).map_err(|e| e.to_string())?;
        got += n as f64;
        if last.elapsed().as_millis() > 200 {
            last = std::time::Instant::now();
            prog(if tot > 0.0 { got / tot } else { -1.0 });
        }
    }
    out.flush().map_err(|e| e.to_string())
}

// unpacks an archive with the system's own tools (Windows 10+: tar.exe, else PowerShell for .zip; Mac: ditto)
fn unpack(arc: &Path, dir: &Path) -> bool {
    let ok = |c: &mut Command| hide(c).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if cfg!(target_os = "macos") {
        return ok(Command::new("/usr/bin/ditto").arg("-x").arg("-k").arg(arc).arg(dir));
    }
    let tar = if cfg!(windows) { PathBuf::from(std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("tar.exe") } else { "tar".into() };
    if ok(Command::new(tar).arg("-xf").arg(arc).arg("-C").arg(dir)) {
        return true;
    }
    if cfg!(target_os = "linux") && ok(Command::new("unzip").arg("-oq").arg(arc).arg("-d").arg(dir)) {
        return true;
    }
    if cfg!(windows) && arc.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
        return ok(Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command"]).arg(format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            q(arc),
            q(dir)
        )));
    }
    false
}

fn find_file(dir: &Path, name: &str, depth: i32) -> Option<PathBuf> {
    let es: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    for e in &es {
        if e.file_type().map(|t| t.is_file()).unwrap_or(false) && e.file_name() == name {
            return Some(e.path());
        }
    }
    if depth > 0 {
        for e in &es {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                if let Some(r) = find_file(&e.path(), name, depth - 1) {
                    return Some(r);
                }
            }
        }
    }
    None
}

#[derive(serde::Deserialize)]
pub struct Src {
    url: String,
    by: String,
}

// Download ffmpeg: tries each source in turn (the first that downloads, unpacks and runs wins).
#[tauri::command]
pub async fn addon_get_ff(app: AppHandle, srcs: Vec<Src>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let x = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let dest = crate::ff::addon_dir();
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let mut last = String::new();
        for s in srcs {
            let r = (|| -> Result<(), String> {
                let tmp = Tmp::new("ff")?;
                let arc = tmp.0.join(if s.url.ends_with(".7z") { "ffmpeg.7z" } else { "ffmpeg.zip" });
                let un = tmp.0.join("x");
                std::fs::create_dir_all(&un).map_err(|e| e.to_string())?;
                say(&app, format!("Downloading ffmpeg from {}…", s.by));
                get(&s.url, &arc, &|f| {
                    say(&app, if f < 0.0 { format!("Downloading ffmpeg from {}…", s.by) } else { format!("Downloading ffmpeg from {}… {}%", s.by, (f * 100.0).round()) })
                })?;
                say(&app, "Unpacking…".into());
                if !unpack(&arc, &un) {
                    // Windows 10's tar.exe has no 7z: use 7-Zip's own small 7zr.exe
                    let z = tmp.0.join("7zr.exe");
                    let ok = cfg!(windows)
                        && s.url.ends_with(".7z")
                        && get("https://www.7-zip.org/a/7zr.exe", &z, &|_| {}).is_ok()
                        && hide(Command::new(&z).arg("x").arg(&arc).arg(format!("-o{}", un.display())).arg("-y"))
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status()
                            .map(|s| s.success())
                            .unwrap_or(false);
                    if !ok {
                        return Err(format!("could not unpack {}", s.url.rsplit('/').next().unwrap_or("")));
                    }
                }
                let f = find_file(&un, x, 5).ok_or(format!("no {x} in the download"))?;
                let out = dest.join(x);
                std::fs::copy(&f, &out).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
                }
                let runs = hide(Command::new(&out).args(["-hide_banner", "-version"])).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
                if !runs {
                    let _ = std::fs::remove_file(&out);
                    return Err("the downloaded ffmpeg does not run on this computer".into());
                }
                Ok(())
            })();
            match r {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(if last.is_empty() { "no download for this computer".into() } else { last })
    })
    .await
    .map_err(|e| e.to_string())?
}

// The NDI® Runtime: Vizrt's own installer, downloaded to a temporary folder and run (Windows: silently, after the
// administrator prompt; Mac: Apple's Installer opens the .pkg). The temporary folder is deleted afterwards.
#[tauri::command]
pub async fn addon_get_ndi(app: AppHandle, url: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let tmp = Tmp::new("ndi")?;
        let f = tmp.0.join(if cfg!(target_os = "macos") { "NDI-Runtime.pkg" } else { "NDI-Runtime.exe" });
        say(&app, "Downloading the NDI® Runtime… 0%".into());
        get(&url, &f, &|x| {
            if x >= 0.0 {
                say(&app, format!("Downloading the NDI® Runtime… {}%", (x * 100.0).round()))
            }
        })?;
        say(&app, "Installing the NDI® Runtime…".into());
        let st = if cfg!(target_os = "macos") {
            Command::new("/usr/bin/open").arg("-W").arg(&f).status()
        } else {
            hide(Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command"]).arg(format!(
                "Start-Process -FilePath '{}' -ArgumentList '/verysilent','/norestart' -Verb RunAs -Wait",
                f.to_string_lossy().replace('\'', "''")
            )))
            .status()
        };
        st.map(|_| ()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
