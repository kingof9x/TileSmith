// Displays and the windows the page opens ("Take over a display", spec sheet, label print preview). Replaces main.js's
// ts-displays, its window open handler and its display / minimised events.
//   - displays(): the list the Output panel shows, in the same shape main.js gives it
//   - new windows: the page only ever opens about:blank and writes into it itself. Each one opens as a plain window;
//     an output window is then moved full screen onto its display by output_place, which the page calls straight
//     after window.open (the window already exists by then: window.open creates it before it returns).
//   - events to the page: "ts-displays-changed" when a display is plugged in, removed or rescaled, "ts-minimized"
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tauri::webview::{NewWindowFeatures, NewWindowResponse};
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Serialize, Clone, PartialEq)]
pub struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
#[derive(Serialize, Clone, PartialEq)]
pub struct Display {
    id: String,
    label: String,
    bounds: Rect,
    scale: f64,
    px: [u32; 2],
    main: bool,
    primary: bool,
}

// The newest windows the page opened that are not placed yet (labels), and a counter for new labels.
#[derive(Default)]
pub struct Opened {
    n: AtomicUsize,
    fresh: Mutex<Vec<String>>,
}

fn id_of(m: &Monitor, i: usize) -> String {
    // the name is stable while the display stays connected; two displays can share one, so add its position
    let p = m.position();
    format!("{}@{},{}", m.name().cloned().unwrap_or_else(|| format!("display{i}")), p.x, p.y)
}

fn same(a: &Monitor, b: &Monitor) -> bool {
    a.position() == b.position() && a.size() == b.size()
}

pub fn list(app: &AppHandle) -> Vec<Display> {
    let all = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();
    let here = app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten());
    all.iter()
        .enumerate()
        .map(|(i, m)| {
            let (p, s, k) = (m.position(), m.size(), m.scale_factor());
            Display {
                id: id_of(m, i),
                label: m.name().cloned().unwrap_or_default(),
                // in the page's own units (logical pixels), like Electron's display bounds
                bounds: Rect {
                    x: (p.x as f64 / k).round() as i32,
                    y: (p.y as f64 / k).round() as i32,
                    width: (s.width as f64 / k).round() as i32,
                    height: (s.height as f64 / k).round() as i32,
                },
                scale: k,
                px: [s.width, s.height],
                main: here.as_ref().is_some_and(|h| same(h, m)),
                primary: primary.as_ref().is_some_and(|h| same(h, m)),
            }
        })
        .collect()
}

#[tauri::command]
pub fn displays(app: AppHandle) -> Vec<Display> {
    list(&app)
}

// window.open from the page. Only blank windows the page writes into itself are allowed; a web link opens in the
// system browser instead, and anything else is refused.
pub fn on_new_window(app: &AppHandle, url: Url, features: NewWindowFeatures) -> NewWindowResponse<tauri::Wry> {
    if url.as_str() != "about:blank" {
        if matches!(url.scheme(), "http" | "https" | "mailto") {
            use tauri_plugin_opener::OpenerExt;
            let _ = app.opener().open_url(url.as_str(), None::<&str>);
        }
        return NewWindowResponse::Deny;
    }
    let st = app.state::<Opened>();
    let label = format!("page-{}", st.n.fetch_add(1, Ordering::Relaxed) + 1);
    let b = WebviewWindowBuilder::new(app, &label, WebviewUrl::External("about:blank".parse().unwrap()))
        .window_features(features)
        .title("TileSmith")
        .inner_size(900.0, 900.0)
        .background_color(tauri::window::Color(255, 255, 255, 255))
        .on_navigation(|u| u.as_str() == "about:blank")
        .on_document_title_changed(|w, t| {
            let _ = w.set_title(&t);
        });
    match b.build() {
        Ok(w) => {
            st.fresh.lock().unwrap().push(label);
            NewWindowResponse::Create { window: w }
        }
        Err(e) => {
            eprintln!("new window: {e}");
            NewWindowResponse::Deny
        }
    }
}

// The page has just opened an output window: put it full screen on display `id`, borderless and above the taskbar.
#[tauri::command]
pub fn output_place(app: AppHandle, id: String) -> Result<(), String> {
    let label = app.state::<Opened>().fresh.lock().unwrap().pop().ok_or("no new window to place")?;
    let w: WebviewWindow = app.get_webview_window(&label).ok_or("the output window closed")?;
    let all = app.available_monitors().map_err(|e| e.to_string())?;
    let m = all.iter().enumerate().find(|(i, m)| id_of(m, *i) == id).map(|(_, m)| m.clone()).ok_or("that display is not connected")?;
    let (p, s) = (*m.position(), *m.size());
    let _ = w.set_title("TileSmith output");
    w.set_decorations(false).map_err(|e| e.to_string())?;
    let _ = w.set_shadow(false);
    let _ = w.set_resizable(false);
    w.set_position(PhysicalPosition::new(p.x, p.y)).map_err(|e| e.to_string())?;
    w.set_size(PhysicalSize::new(s.width, s.height)).map_err(|e| e.to_string())?;
    let _ = w.set_background_color(Some(tauri::window::Color(0, 0, 0, 255)));
    #[cfg(target_os = "macos")]
    let _ = w.set_simple_fullscreen(true);
    #[cfg(not(target_os = "macos"))]
    let _ = w.set_fullscreen_on_monitor(PhysicalPosition::new(p.x as f64, p.y as f64));
    let _ = w.set_always_on_top(true);
    let _ = w.set_focus();
    Ok(())
}

// Watches the displays (there is no cross-platform event for them) and tells the page when the list changes.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last = list(&app);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = list(&app);
            // which display shows the TileSmith window ("main") moving does not count as a change
            let key = |v: &Vec<Display>| v.iter().map(|d| (d.id.clone(), d.px, d.scale.to_bits())).collect::<Vec<_>>();
            if key(&now) != key(&last) {
                let _ = app.emit_to("main", "ts-displays-changed", ());
            }
            last = now;
        }
    });
}
