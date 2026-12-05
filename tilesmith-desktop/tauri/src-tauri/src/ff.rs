// ffmpeg video export (HAP, ProRes …), replacing the Node.js child_process calls the page makes in the Electron build.
// The page finds an ffmpeg that has the encoder it needs (ff_find), asks where to write (ff_out: Videos/TileSmith, Movies
// on Mac, the same folder Electron uses), starts it (ff_spawn) and writes raw RGBA frames to its input (ff_write, or
// ff_write_shared on Windows, where the frame comes through WebView2 shared memory like NDI®). ffmpeg's messages and
// its exit come back to the page as "ts-ff" events.
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default)]
pub struct Ff {
    // one running ffmpeg per id (made by the page): its input, and the process to stop it
    procs: Mutex<HashMap<u32, (Arc<Mutex<Option<ChildStdin>>>, Arc<Mutex<Child>>)>>,
}

#[derive(Serialize, Clone)]
struct Ev {
    id: u32,
    err: Option<String>,
    code: Option<i32>,
}

fn hide(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())
}

// TileSmith's add-ons folder, the same one the Electron build downloads ffmpeg and NDI® into
pub fn addon_dir() -> PathBuf {
    if cfg!(windows) {
        std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| home().join("AppData").join("Roaming")).join("TileSmith").join("addons")
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support").join("TileSmith").join("addons")
    } else {
        std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".config")).join("TileSmith").join("addons")
    }
}

fn candidates(app: &AppHandle) -> Vec<PathBuf> {
    let x = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut c: Vec<PathBuf> = vec![];
    if let Ok(e) = std::env::var("TILESMITH_FFMPEG") {
        c.push(e.into());
    }
    c.push(addon_dir().join(x));
    if let Ok(r) = app.path().resource_dir() {
        c.push(r.join(x));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
        c.push(d.join(x));
    }
    let h = home();
    if cfg!(target_os = "linux") {
        for d in ["/usr/bin", "/usr/local/bin", "/snap/bin", "/var/lib/flatpak/exports/bin"] {
            c.push(PathBuf::from(d).join(x));
        }
        c.push(h.join(".local").join("bin").join(x));
        c.push(h.join("bin").join(x));
    }
    if cfg!(target_os = "macos") {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
            c.push(PathBuf::from(d).join(x));
        }
        c.push(h.join("bin").join(x));
    }
    // and anything on PATH
    if let Some(p) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&p) {
            c.push(d.join(x));
        }
    }
    c
}

// does this line of `ffmpeg -encoders` list video encoder `enc`? ( " V....D hap   Vidvox Hap")
fn has_encoder(list: &str, enc: &str) -> bool {
    list.lines().any(|l| {
        let mut w = l.split_whitespace();
        matches!((w.next(), w.next()), (Some(f), Some(n)) if f.starts_with('V') && n == enc)
    })
}

#[derive(Serialize)]
pub struct Found {
    path: String,
    hap: bool,
}

// the first ffmpeg that has encoder `enc` ("" = any ffmpeg); also says whether it can write HAP (for Info › Add-ons)
#[tauri::command]
pub async fn ff_find(app: AppHandle, enc: String) -> Option<Found> {
    let mut any: Option<Found> = None;
    for f in candidates(&app) {
        if !f.is_file() {
            continue;
        }
        let Ok(o) = hide(Command::new(&f).args(["-hide_banner", "-encoders"])).stdin(Stdio::null()).stderr(Stdio::null()).output() else { continue };
        let list = String::from_utf8_lossy(&o.stdout);
        if list.is_empty() {
            continue;
        }
        let found = Found { path: f.to_string_lossy().into(), hap: has_encoder(&list, "hap") };
        if !enc.is_empty() && has_encoder(&list, &enc) {
            return Some(found);
        }
        if enc.is_empty() && found.hap {
            return Some(found);
        }
        if any.is_none() {
            any = Some(found);
        }
    }
    if enc.is_empty() { any } else { None }
}

fn videos() -> PathBuf {
    home().join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join("TileSmith")
}

// the full path for a new video called `name` in Videos/TileSmith (made if needed)
#[tauri::command]
pub fn ff_out(name: String) -> Result<String, String> {
    let d = videos();
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let n: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    Ok(d.join(n).to_string_lossy().into())
}

// deletes a video the page started but cancelled (only ever inside Videos/TileSmith)
#[tauri::command]
pub fn ff_remove(path: String) {
    let p = PathBuf::from(&path);
    if p.parent() == Some(videos().as_path()) {
        let _ = std::fs::remove_file(p);
    }
}

// shows a finished video in Explorer / Finder
#[tauri::command]
pub fn ff_reveal(app: AppHandle, path: String) {
    use tauri_plugin_opener::OpenerExt;
    let _ = app.opener().reveal_item_in_dir(path);
}

// starts ffmpeg `exe` with `args` (the page's own argument list, ending in the output file)
#[tauri::command]
pub fn ff_spawn(app: AppHandle, id: u32, exe: String, args: Vec<String>) -> Result<(), String> {
    let mut ch = hide(Command::new(&exe).args(&args))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start ffmpeg ({exe}): {e}"))?;
    let stdin = Arc::new(Mutex::new(ch.stdin.take()));
    let mut stderr = ch.stderr.take();
    let child = Arc::new(Mutex::new(ch));
    app.state::<Ff>().procs.lock().unwrap().insert(id, (stdin, child.clone()));
    let a = app.clone();
    std::thread::spawn(move || {
        if let Some(e) = stderr.as_mut() {
            let mut b = [0u8; 4096];
            while let Ok(n) = e.read(&mut b) {
                if n == 0 {
                    break;
                }
                let _ = a.emit_to("main", "ts-ff", Ev { id, err: Some(String::from_utf8_lossy(&b[..n]).into()), code: None });
            }
        }
        // ffmpeg closed its messages: wait for it to end
        let code = loop {
            match child.lock().unwrap().try_wait() {
                Ok(Some(s)) => break s.code().unwrap_or(-1),
                Ok(None) => {}
                Err(_) => break -1,
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        a.state::<Ff>().procs.lock().unwrap().remove(&id);
        let _ = a.emit_to("main", "ts-ff", Ev { id, err: None, code: Some(code) });
    });
    Ok(())
}

impl Ff {
    // writes one frame `count` times to ffmpeg's input (blocks until ffmpeg has taken it)
    pub fn write(&self, id: u32, data: &[u8], count: u32) -> Result<(), String> {
        let si = self.procs.lock().unwrap().get(&id).map(|p| p.0.clone()).ok_or("ffmpeg has stopped")?;
        let mut g = si.lock().unwrap();
        let w = g.as_mut().ok_or("ffmpeg input is closed")?;
        for _ in 0..count.max(1) {
            w.write_all(data).map_err(|e| format!("ffmpeg stopped taking frames: {e}"))?;
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn ff_write(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let id = crate::num(&request, "id")?;
    let count = crate::num(&request, "count")?;
    app.state::<Ff>().write(id, crate::raw(&request)?, count)
}

// closes ffmpeg's input so it finishes the file (it then exits on its own)
#[tauri::command]
pub fn ff_end(app: AppHandle, id: u32) {
    if let Some(p) = app.state::<Ff>().procs.lock().unwrap().get(&id) {
        p.0.lock().unwrap().take();
    }
}

#[tauri::command]
pub fn ff_kill(app: AppHandle, id: u32) {
    let p = app.state::<Ff>().procs.lock().unwrap().get(&id).map(|p| p.1.clone());
    if let Some(c) = p {
        let _ = c.lock().unwrap().kill();
    }
}

pub fn kill_all(app: &AppHandle) {
    let all: Vec<_> = app.state::<Ff>().procs.lock().unwrap().values().map(|p| p.1.clone()).collect();
    for c in all {
        let _ = c.lock().unwrap().kill();
    }
}
