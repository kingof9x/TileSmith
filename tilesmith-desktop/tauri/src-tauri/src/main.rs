// TileSmith desktop on Tauri (trial). This replaces Electron's main.js and the Node.js calls the page makes in the
// Electron build. It opens one window on the shared app page (../app/index.html, copied to ../dist by
// scripts/prepare.js together with src/tauri-bridge.js) and gives the page, through window.TSM, what a web page cannot
// do itself:
//   - save files where the person picks (system Save dialog), and stream a video recording to a file
//   - open web and mail links in the system browser / mail app; the window itself only ever shows the app
//   - keep the computer awake while NDI® or a recording runs
//   - real NDI® output (ndi.rs), and Spout output on Windows (spout.rs)
//   - the displays, "Take over a display" output windows and the other windows the page opens (display.rs)
// Big data (exports, video, NDI® frames) arrives as raw bytes with its details in x-ts-* headers.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod addons;
mod display;
mod update;
mod ff;
mod ndi;
#[cfg(windows)]
mod shm;
#[cfg(windows)]
mod spout;

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Default)]
struct Streams {
    next: AtomicU32,
    open: Mutex<HashMap<u32, (PathBuf, String, std::fs::File)>>,
}

#[derive(Default)]
struct Awake(Mutex<Option<keepawake::KeepAwake>>);

fn header(r: &Request<'_>, k: &str) -> Result<String, String> {
    let v = r.headers().get(format!("x-ts-{k}")).ok_or(format!("missing {k}"))?;
    let v = v.to_str().map_err(|e| e.to_string())?;
    Ok(percent_encoding::percent_decode_str(v).decode_utf8_lossy().into_owned())
}
fn num<T: std::str::FromStr>(r: &Request<'_>, k: &str) -> Result<T, String> {
    header(r, k)?.parse::<T>().map_err(|_| format!("bad {k}"))
}
fn raw<'a>(r: &'a Request<'_>) -> Result<&'a [u8], String> {
    match r.body() {
        InvokeBody::Raw(b) => Ok(b),
        _ => Err("expected raw bytes".into()),
    }
}
// a plain file name: no folders, nothing Windows refuses
fn safe(n: &str) -> String {
    let s: String = n.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    if s.trim().is_empty() { "tilesmith".into() } else { s }
}
fn ask_save(app: &AppHandle, name: &str) -> Result<Option<PathBuf>, String> {
    match app.dialog().file().set_file_name(safe(name)).blocking_save_file() {
        Some(p) => p.into_path().map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

// TSM.saveFile: the Save dialog, then write the bytes. true = saved, false = cancelled.
#[tauri::command]
async fn save_file(app: AppHandle, request: Request<'_>) -> Result<bool, String> {
    let name = header(&request, "name")?;
    let data = raw(&request)?;
    let Some(p) = ask_save(&app, &name)? else { return Ok(false) };
    std::fs::write(&p, data).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(true)
}

// TSM.openStream: a recording is written to a temporary file piece by piece; finishing asks where to keep it.
#[tauri::command]
fn stream_open(app: AppHandle, st: State<'_, Streams>, name: String) -> Result<u32, String> {
    let id = st.next.fetch_add(1, Ordering::Relaxed) + 1;
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("recordings");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("{id}-{}", safe(&name)));
    let f = std::fs::File::create(&p).map_err(|e| e.to_string())?;
    st.open.lock().unwrap().insert(id, (p, name, f));
    Ok(id)
}
#[tauri::command]
async fn stream_append(st: State<'_, Streams>, request: Request<'_>) -> Result<(), String> {
    let id: u32 = num(&request, "id")?;
    let data = raw(&request)?;
    let mut g = st.open.lock().unwrap();
    let (_, _, f) = g.get_mut(&id).ok_or("recording is not open")?;
    f.write_all(data).map_err(|e| e.to_string())
}
#[tauri::command]
async fn stream_finish(app: AppHandle, st: State<'_, Streams>, id: u32, keep: bool) -> Result<bool, String> {
    let (tmp, name, f) = st.open.lock().unwrap().remove(&id).ok_or("recording is not open")?;
    drop(f);
    let dest = if keep { ask_save(&app, &name)? } else { None };
    let r = match dest {
        Some(d) => std::fs::rename(&tmp, &d).or_else(|_| std::fs::copy(&tmp, &d).map(|_| ())).map(|_| true).map_err(|e| e.to_string()),
        None => Ok(false),
    };
    let _ = std::fs::remove_file(&tmp);
    r
}

// TSM.openUrl: web and mail links only, in the system browser / mail app
#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    let u = url.to_lowercase();
    if !(u.starts_with("https://") || u.starts_with("http://") || u.starts_with("mailto:")) {
        return Err("only web and mail links can be opened".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

// TSM.keepAwake: stop the system sleeping or napping the app while NDI® or a recording runs
#[tauri::command]
fn keep_awake(aw: State<'_, Awake>, on: bool) -> Result<(), String> {
    let mut g = aw.0.lock().unwrap();
    if on && g.is_none() {
        *g = Some(
            keepawake::Builder::default()
                .idle(true)
                .sleep(true)
                .reason("TileSmith is sending video")
                .app_name("TileSmith")
                .app_reverse_domain("com.tilesmith.tauri")
                .create()
                .map_err(|e| e.to_string())?,
        );
    } else if !on {
        *g = None;
    }
    Ok(())
}

// TSM.openManual: the user manual that ships with the app (in the language chosen, when that one ships), opened in the
// system's PDF viewer so it works offline. false = no manual here (the page then opens the latest one on GitHub).
#[tauri::command]
fn open_manual(app: AppHandle, lang: String) -> bool {
    let Some(dir) = res_dir(&app).map(|d| d.join("manual")) else { return false };
    let ok = |l: &str| !l.is_empty() && l.len() <= 10 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let tr = dir.join(format!("TileSmith-Manual-{lang}.pdf"));
    let pdf = if lang != "en" && ok(&lang) && tr.exists() { tr } else { dir.join("TileSmith-Manual.pdf") };
    pdf.exists() && app.opener().open_path(pdf.to_string_lossy(), None::<&str>).is_ok()
}

fn res_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().resource_dir().ok()
}
#[tauri::command]
async fn ndi_load(app: AppHandle, n: State<'_, ndi::Ndi>) -> Result<String, String> {
    n.load(res_dir(&app)).map(|l| l.from.clone())
}
#[tauri::command]
async fn ndi_create(app: AppHandle, n: State<'_, ndi::Ndi>, id: u32, name: String) -> Result<(), String> {
    n.create(res_dir(&app), id, &name)
}
#[tauri::command]
async fn ndi_send(n: State<'_, ndi::Ndi>, request: Request<'_>) -> Result<(), String> {
    let data = raw(&request)?;
    n.send(
        num(&request, "id")?,
        num(&request, "w")?,
        num(&request, "h")?,
        num(&request, "n")?,
        num(&request, "d")?,
        num(&request, "stride")?,
        data,
    )
}
#[tauri::command]
fn ndi_destroy(app: AppHandle, n: State<'_, ndi::Ndi>, id: u32) {
    n.destroy(id);
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window("main") {
        app.state::<shm::Shm>().close(&w, id);
    }
    #[cfg(not(windows))]
    let _ = app;
}

// Windows: shared memory for NDI® source `id` (see shm.rs). false = not available here, use ndi_send.
#[tauri::command]
async fn ndi_shared(app: AppHandle, id: u32, size: usize) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let w = app.get_webview_window("main").ok_or("no window")?;
        app.state::<shm::Shm>().create(&w, id, size)?;
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, size);
        Ok(false)
    }
}
// Windows: send the frame the page has just written into source `id`'s shared memory
#[tauri::command]
async fn ndi_send_shared(app: AppHandle, n: State<'_, ndi::Ndi>, id: u32, w: i32, h: i32, rate_n: i32, rate_d: i32) -> Result<(), String> {
    #[cfg(windows)]
    {
        let len = (w.max(0) as usize) * (h.max(0) as usize) * 4;
        app.state::<shm::Shm>().with(id, len, |px| n.send(id, w, h, rate_n, rate_d, w * 4, px))?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, n, id, w, h, rate_n, rate_d);
        Err("shared memory is only used on Windows".into())
    }
}

// Spout (Windows): a sender for the page's sender `id` on graphics card `gpu` (-1 = Automatic). Frames go through
// shared memory like NDI®; see spout.rs.
#[tauri::command]
async fn spout_create(app: AppHandle, id: u32, name: String, gpu: i32) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        let r = app.state::<spout::Spout>().create(res_dir(&app), id, &name, gpu)?;
        serde_json::to_value(r).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, name, gpu);
        Err("Spout is only on Windows".into())
    }
}
#[tauri::command]
async fn spout_send_shared(app: AppHandle, id: u32, w: u32, h: u32) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let len = (w as usize) * (h as usize) * 4;
        app.state::<shm::Shm>().with(id, len, |px| app.state::<spout::Spout>().send(id, w, h, px))?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, w, h);
        Err("Spout is only on Windows".into())
    }
}
#[tauri::command]
async fn spout_destroy(app: AppHandle, id: u32) {
    #[cfg(windows)]
    {
        app.state::<spout::Spout>().destroy(id);
        if let Some(w) = app.get_webview_window("main") {
            app.state::<shm::Shm>().close(&w, id);
        }
    }
    #[cfg(not(windows))]
    let _ = (app, id);
}

// Windows: write the frame the page has just put in shared memory `id` to ffmpeg, `count` times (see ff.rs)
#[tauri::command]
async fn ff_write_shared(app: AppHandle, id: u32, len: usize, count: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        app.state::<shm::Shm>().with(id, len, |px| app.state::<ff::Ff>().write(id, px, count))?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id, len, count);
        Err("shared memory is only used on Windows".into())
    }
}
#[tauri::command]
async fn shm_close(app: AppHandle, id: u32) {
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window("main") {
        app.state::<shm::Shm>().close(&w, id);
    }
    #[cfg(not(windows))]
    let _ = (app, id);
}

// The window only ever shows the app itself (and blank windows the app writes into). A link that would take it
// anywhere else is stopped; web and mail links open in the system browser / mail app instead.
fn app_url(u: &tauri::Url) -> bool {
    matches!(u.scheme(), "tauri" | "about" | "data" | "blob")
        || (matches!(u.scheme(), "http" | "https") && u.host_str() == Some("tauri.localhost"))
        || (cfg!(debug_assertions) && u.host_str() == Some("localhost"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(ndi::Ndi::default())
        .manage(Streams::default())
        .manage(Awake::default())
        .manage(display::Opened::default())
        .manage(ff::Ff::default())
        .invoke_handler(tauri::generate_handler![
            save_file,
            stream_open,
            stream_append,
            stream_finish,
            open_url,
            keep_awake,
            open_manual,
            ndi_load,
            ndi_create,
            ndi_send,
            ndi_destroy,
            ndi_shared,
            ndi_send_shared,
            display::displays,
            display::output_place,
            spout_create,
            spout_send_shared,
            spout_destroy,
            ff::ff_find,
            ff::ff_out,
            ff::ff_remove,
            ff::ff_reveal,
            ff::ff_spawn,
            ff::ff_write,
            ff_write_shared,
            ff::ff_end,
            ff::ff_kill,
            shm_close,
            addons::addon_scan,
            addons::addon_get_ff,
            addons::addon_get_ndi,
            update::update_install
        ])
        .setup(|app| {
            // what the page needs to know before its script runs: whether Spout is built in, and its graphics cards
            #[allow(unused_mut)]
            let mut share = String::from("null");
            #[cfg(windows)]
            {
                app.manage(shm::Shm::default());
                app.manage(spout::Spout::default());
                let log = app.path().app_data_dir().ok();
                if let Some(i) = app.state::<spout::Spout>().info(res_dir(app.handle()), log) {
                    share = serde_json::to_string(&i).unwrap_or(share);
                }
            }
            let cfg = app.config().app.windows.first().cloned().ok_or("no window in tauri.conf.json")?;
            let h = app.handle().clone();
            let h2 = app.handle().clone();
            let w = tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?
                .on_new_window(move |u, f| display::on_new_window(&h2, u, f))
                .initialization_script(format!(
                    "window.__TS_SHARE__={share};window.__TS_UPDATE__={};",
                    serde_json::to_string(&update::info()).unwrap_or("null".into())
                ))
                .on_navigation(move |u| {
                    if app_url(u) {
                        return true;
                    }
                    if matches!(u.scheme(), "http" | "https" | "mailto") {
                        let _ = h.opener().open_url(u.as_str(), None::<&str>);
                    }
                    false
                })
                .build()?;
            // tell the page when the window is minimised or back, so it pauses drawing while nothing is shown
            let (w2, was) = (w.clone(), std::sync::atomic::AtomicBool::new(false));
            let h3 = app.handle().clone();
            w.on_window_event(move |e| {
                // closing the TileSmith window closes its output windows and the rest of the app too
                if let tauri::WindowEvent::Destroyed = e {
                    h3.exit(0);
                }
                if matches!(e, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Focused(_)) {
                    let m = w2.is_minimized().unwrap_or(false) || !w2.is_visible().unwrap_or(true);
                    if was.swap(m, Ordering::Relaxed) != m {
                        let _ = w2.emit("ts-minimized", m);
                    }
                }
            });
            display::watch(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("TileSmith could not start")
        .run(|app, ev| {
            if let tauri::RunEvent::ExitRequested { .. } = ev {
                app.state::<ndi::Ndi>().destroy_all();
                ff::kill_all(app);
                #[cfg(windows)]
                app.state::<spout::Spout>().destroy_all();
            }
        });
}
