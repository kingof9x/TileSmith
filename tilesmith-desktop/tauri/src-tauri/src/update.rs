// "Update now" for the Tauri version: downloads this version's file from the latest GitHub release (the files the
// "Tauri release files" workflow adds: TileSmith-Tauri-windows-setup.exe and so on), checks its SHA-256 against the
// digest GitHub publishes, then hands over to a small helper that waits for TileSmith to close, installs the new
// version and starts it again. Same plan as the Electron build's updater (see updInstall in the page).
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone)]
pub struct Info {
    // win-setup, win-portable, mac-app, appimage, or "" when this copy cannot update itself (then: Download)
    mode: String,
    asset: String,
}

fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}
fn mac_app() -> Option<PathBuf> {
    let e = exe()?;
    let s = e.to_string_lossy();
    let i = s.find(".app/Contents/MacOS/")?;
    Some(PathBuf::from(&s[..i + 4]))
}
fn writable(p: &std::path::Path) -> bool {
    std::fs::metadata(p).map(|m| !m.permissions().readonly()).unwrap_or(false)
        && tempfile_in(p.parent().unwrap_or(p))
}
fn tempfile_in(d: &std::path::Path) -> bool {
    let f = d.join(format!(".tilesmith-write-test-{}", std::process::id()));
    let ok = std::fs::write(&f, b"").is_ok();
    let _ = std::fs::remove_file(&f);
    ok
}

pub fn info() -> Info {
    let (mode, asset) = if cfg!(windows) {
        let dir = exe().and_then(|e| e.parent().map(|p| p.to_path_buf()));
        // the NSIS installer puts an uninstaller next to the program; the portable exe runs on its own
        if dir.is_some_and(|d| d.join("uninstall.exe").exists()) {
            ("win-setup", "TileSmith-Tauri-windows-setup.exe")
        } else {
            ("win-portable", "TileSmith-Tauri-windows-portable.exe")
        }
    } else if cfg!(target_os = "macos") {
        match mac_app() {
            Some(a) if writable(&a) => ("mac-app", "TileSmith-Tauri-mac-universal.dmg"),
            _ => ("", ""),
        }
    } else if std::env::var_os("APPIMAGE").is_some() {
        ("appimage", "TileSmith-Tauri-linux-x64.AppImage")
    } else {
        ("", "")
    };
    Info { mode: mode.into(), asset: asset.into() }
}

fn q(p: &std::path::Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "''"))
}
fn sq(p: &std::path::Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

#[tauri::command]
pub async fn update_install(app: AppHandle, url: String, digest: String, tag: String) -> Result<(), String> {
    let inf = info();
    if inf.mode.is_empty() {
        return Err("this copy of TileSmith cannot update itself; use Download".into());
    }
    let a = app.clone();
    let say = move |t: String| {
        let _ = a.emit_to("main", "ts-update", t);
    };
    let (dir, file) = tauri::async_runtime::spawn_blocking({
        let say = say.clone();
        let (url, digest, tag, asset) = (url.clone(), digest.clone(), tag.clone(), inf.asset.clone());
        move || -> Result<(PathBuf, PathBuf), String> {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            let dir = std::env::temp_dir().join(format!("tilesmith-update-{t}"));
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join(&asset);
            say(format!("Downloading TileSmith {tag}…"));
            crate::addons::get(&url, &file, &|f| {
                say(if f < 0.0 { format!("Downloading TileSmith {tag}…") } else { format!("Downloading TileSmith {tag}… {}%", (f * 100.0).round()) })
            })?;
            // GitHub lists a SHA-256 for every release file: the download must match it before it is run
            if let Some(want) = digest.strip_prefix("sha256:") {
                let mut h = Sha256::new();
                let mut f = std::fs::File::open(&file).map_err(|e| e.to_string())?;
                let mut b = vec![0u8; 1 << 16];
                loop {
                    let n = f.read(&mut b).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    h.update(&b[..n]);
                }
                let got: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
                if !got.eq_ignore_ascii_case(want) {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err("the download does not match the file GitHub published (SHA-256 differs). Nothing was installed; try again.".into());
                }
            }
            Ok((dir, file))
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    say(format!("Installing TileSmith {tag}. TileSmith closes now and opens again when it is done."));
    let pid = std::process::id();
    let me = exe().ok_or("cannot find TileSmith's own program")?;
    let mut c = match inf.mode.as_str() {
        "win-setup" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command"]).arg(format!(
                "try{{Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue}}catch{{}};$r=Start-Process -FilePath {} -ArgumentList '/S' -Wait -PassThru;Add-Content {} ('setup exit '+$r.ExitCode);Start-Process -FilePath {}",
                q(&file),
                q(&dir.join("update.log")),
                q(&me)
            ));
            c
        }
        "win-portable" => {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command"]).arg(format!(
                "try{{Wait-Process -Id {pid} -Timeout 60 -ErrorAction SilentlyContinue}}catch{{}};for($i=0;$i -lt 20;$i++){{try{{Copy-Item -Force {} {};break}}catch{{Start-Sleep 1}}}};Start-Process -FilePath {}",
                q(&file),
                q(&me),
                q(&me)
            ));
            c
        }
        "mac-app" => {
            let appb = mac_app().ok_or("cannot find TileSmith's app bundle")?;
            let new = PathBuf::from(format!("{}.new", appb.to_string_lossy()));
            let sh = dir.join("update.sh");
            std::fs::write(
                &sh,
                format!(
                    "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.5; done\nM=$(mktemp -d)\nhdiutil attach -nobrowse -quiet -mountpoint \"$M\" {f} || {{ open {a}; exit 1; }}\nS=$(ls -d \"$M\"/*.app | head -1)\nrm -rf {n}\nditto \"$S\" {n} && rm -rf {a} && mv {n} {a}\nhdiutil detach -quiet \"$M\"\nxattr -cr {a} 2>/dev/null\nopen {a}\n",
                    f = sq(&file),
                    a = sq(&appb),
                    n = sq(&new)
                ),
            )
            .map_err(|e| e.to_string())?;
            let mut c = Command::new("/bin/sh");
            c.arg(sh);
            c
        }
        _ => {
            let old = PathBuf::from(std::env::var_os("APPIMAGE").ok_or("not running as an AppImage")?);
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg(format!(
                "while kill -0 {pid} 2>/dev/null; do sleep 0.5; done; cp -f {f} {o} && chmod +x {o}; {o} >/dev/null 2>&1 &",
                f = sq(&file),
                o = sq(&old)
            ));
            c
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_0008); // no window, detached
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("could not start the installer: {e}"))?;
    let h = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        h.exit(0);
    });
    Ok(())
}
