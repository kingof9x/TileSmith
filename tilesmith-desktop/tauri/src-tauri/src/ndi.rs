// Real NDI® output. Loads the NDI® runtime library at run time (TileSmith's built-in copy next to the app, or an
// installed NDI® Runtime / NDI® Tools) and calls the same four functions the Electron build calls through koffi:
// initialize, create a sender, send a video frame, destroy. Frames arrive from the page as raw RGBX bytes.
use libloading::Library;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::path::PathBuf;
use std::sync::Mutex;

#[repr(C)]
struct SendCreate {
    p_ndi_name: *const c_char,
    p_groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
struct VideoFrameV2 {
    xres: i32,
    yres: i32,
    four_cc: u32,
    frame_rate_n: i32,
    frame_rate_d: i32,
    picture_aspect_ratio: f32,
    frame_format_type: i32,
    timecode: i64,
    p_data: *const u8,
    line_stride_in_bytes: i32,
    p_metadata: *const c_char,
    timestamp: i64,
}

type FnInit = unsafe extern "C" fn() -> bool;
type FnCreate = unsafe extern "C" fn(*const SendCreate) -> *mut c_void;
type FnSend = unsafe extern "C" fn(*mut c_void, *const VideoFrameV2);
type FnDestroy = unsafe extern "C" fn(*mut c_void);

pub struct Lib {
    _lib: Library,
    create: FnCreate,
    send: FnSend,
    destroy: FnDestroy,
    pub from: String,
}

#[derive(Default)]
pub struct Ndi {
    lib: Mutex<Option<&'static Lib>>,
    // sender id (made by the page) -> NDI® instance pointer
    senders: Mutex<HashMap<u32, usize>>,
}

const RGBX: u32 = u32::from_le_bytes(*b"RGBX");
const NAME: &str = if cfg!(target_os = "windows") {
    "Processing.NDI.Lib.x64.dll"
} else if cfg!(target_os = "macos") {
    "libndi.dylib"
} else {
    "libndi.so.6"
};

// Where to look, in order: TileSmith's own copy (resources/ndi), then the installed runtime.
pub fn candidates(res: Option<PathBuf>) -> Vec<(PathBuf, &'static str)> {
    let mut c: Vec<(PathBuf, &'static str)> = vec![];
    if let Some(r) = res {
        c.push((r.join("ndi").join(NAME), "built-in NDI® runtime"));
    }
    let mut env: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| k.to_uppercase().starts_with("NDI_RUNTIME_DIR_V"))
        .collect();
    env.sort();
    env.reverse();
    for (_, v) in env {
        c.push((PathBuf::from(&v).join(NAME), "installed NDI® Runtime"));
        if cfg!(target_os = "linux") {
            c.push((PathBuf::from(&v).join("libndi.so"), "installed NDI® Runtime"));
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs: Vec<String> = if cfg!(target_os = "macos") {
        vec![
            "/usr/local/lib".into(),
            "/opt/homebrew/lib".into(),
            "/Library/NDI SDK for Apple/lib/macOS".into(),
            "/Library/NDI/lib".into(),
        ]
    } else if cfg!(target_os = "linux") {
        vec![
            "/usr/local/lib".into(),
            "/usr/lib".into(),
            "/usr/lib/x86_64-linux-gnu".into(),
            "/usr/lib/aarch64-linux-gnu".into(),
            "/usr/lib64".into(),
            "/opt/ndi/lib".into(),
            "/opt/NDI SDK for Linux/lib/x86_64-linux-gnu".into(),
            format!("{home}/.local/lib"),
            format!("{home}/NDI SDK for Linux/lib/x86_64-linux-gnu"),
        ]
    } else {
        vec![]
    };
    for d in dirs {
        c.push((PathBuf::from(&d).join(NAME), "installed NDI® Runtime"));
        if cfg!(target_os = "linux") {
            c.push((PathBuf::from(&d).join("libndi.so"), "installed NDI® Runtime"));
        }
    }
    if cfg!(target_os = "windows") {
        for base in ["ProgramFiles", "ProgramW6432"].iter().filter_map(|k| std::env::var(k).ok()) {
            if let Some(f) = walk(&PathBuf::from(base).join("NDI"), 3) {
                c.push((f, "installed NDI® Runtime"));
            }
        }
    }
    c
}

fn walk(d: &PathBuf, depth: i32) -> Option<PathBuf> {
    if depth < 0 {
        return None;
    }
    let f = d.join(NAME);
    if f.exists() {
        return Some(f);
    }
    for e in std::fs::read_dir(d).ok()?.flatten() {
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            if let Some(r) = walk(&e.path(), depth - 1) {
                return Some(r);
            }
        }
    }
    None
}

impl Ndi {
    pub fn load(&self, res: Option<PathBuf>) -> Result<&'static Lib, String> {
        let mut g = self.lib.lock().unwrap();
        if let Some(l) = *g {
            return Ok(l);
        }
        let mut last = String::new();
        for (f, from) in candidates(res) {
            if !f.exists() {
                continue;
            }
            match unsafe { open(&f, from) } {
                Ok(l) => {
                    let l: &'static Lib = Box::leak(Box::new(l));
                    *g = Some(l);
                    return Ok(l);
                }
                Err(e) => last = e,
            }
        }
        Err(format!(
            "NDI® runtime not found or failed to load ({NAME}). Install the NDI® Runtime or NDI® Tools from ndi.video, then relaunch.{}",
            if last.is_empty() { String::new() } else { format!(" {last}") }
        ))
    }

    pub fn create(&self, res: Option<PathBuf>, id: u32, name: &str) -> Result<(), String> {
        let l = self.load(res)?;
        let n = CString::new(name.replace('\0', "")).map_err(|e| e.to_string())?;
        let opts = SendCreate { p_ndi_name: n.as_ptr(), p_groups: std::ptr::null(), clock_video: false, clock_audio: false };
        let inst = unsafe { (l.create)(&opts) };
        if inst.is_null() {
            return Err(format!("Could not create the NDI® source {name}"));
        }
        self.senders.lock().unwrap().insert(id, inst as usize);
        Ok(())
    }

    // The page sends at most one frame per sender at a time, so one sender is never used by two threads at once.
    pub fn send(&self, id: u32, w: i32, h: i32, n: i32, d: i32, stride: i32, data: &[u8]) -> Result<(), String> {
        let l = (*self.lib.lock().unwrap()).ok_or("NDI® is not loaded")?;
        let inst = *self.senders.lock().unwrap().get(&id).ok_or("NDI® source was stopped")?;
        if w <= 0 || h <= 0 || stride < w * 4 || data.len() < (stride as usize) * (h as usize) {
            return Err(format!("bad NDI® frame: {w}×{h}, {} bytes", data.len()));
        }
        let f = VideoFrameV2 {
            xres: w,
            yres: h,
            four_cc: RGBX,
            frame_rate_n: n,
            frame_rate_d: d.max(1),
            picture_aspect_ratio: w as f32 / h as f32,
            frame_format_type: 1,
            timecode: i64::MAX,
            p_data: data.as_ptr(),
            line_stride_in_bytes: stride,
            p_metadata: std::ptr::null(),
            timestamp: 0,
        };
        // send_video_v2 is synchronous: NDI® has finished with the pixels when it returns
        unsafe { (l.send)(inst as *mut c_void, &f) };
        Ok(())
    }

    pub fn destroy(&self, id: u32) {
        let inst = self.senders.lock().unwrap().remove(&id);
        if let (Some(inst), Some(l)) = (inst, *self.lib.lock().unwrap()) {
            unsafe { (l.destroy)(inst as *mut c_void) };
        }
    }

    pub fn destroy_all(&self) {
        let ids: Vec<u32> = self.senders.lock().unwrap().keys().copied().collect();
        for id in ids {
            self.destroy(id);
        }
    }
}

unsafe fn open(f: &PathBuf, from: &str) -> Result<Lib, String> {
    let lib = Library::new(f).map_err(|e| format!("{}: {e}", f.display()))?;
    let init: FnInit = *lib.get::<FnInit>(b"NDIlib_initialize\0").map_err(|e| e.to_string())?;
    let create: FnCreate = *lib.get::<FnCreate>(b"NDIlib_send_create\0").map_err(|e| e.to_string())?;
    let send: FnSend = *lib.get::<FnSend>(b"NDIlib_send_send_video_v2\0").map_err(|e| e.to_string())?;
    let destroy: FnDestroy = *lib.get::<FnDestroy>(b"NDIlib_send_destroy\0").map_err(|e| e.to_string())?;
    if !init() {
        return Err("NDI® initialize failed (CPU not supported?)".into());
    }
    Ok(Lib { _lib: lib, create, send, destroy, from: from.into() })
}
