//! NDI® and Spout output (Output options): one thread sends every canvas at the chosen frame rate, whether the window
//! is shown, hidden or minimised (the output clock, ocTick in today's app). It keeps its own copy of the canvases,
//! sent from the window after each change, and draws them on the CPU, redrawing only the walls whose patterns move.
//! The clock is the window's, so the outputs move in step with the viewport.
//!
//! NDI®: the NDI® runtime (an installed NDI® Runtime or NDI® Tools, or TileSmith's add-ons folder) is loaded when it
//! starts, as in today's app; one NDI® source per canvas, the first named after "NDI® source name", the others
//! "<name> - <canvas>". Frames go as RGBX (the canvas is always opaque, so NDI® skips the alpha channel).
//! Spout (Windows): SpoutDX.dll (Spout SDK, BSD licence) is built into the app and written next to the settings
//! the first time Spout starts. One sender per canvas, on the graphics card picked under Spout options.
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tilesmith_core::project::Canvas;

/// the canvases as the window last had them
pub struct Snap {
    pub cvs: Vec<Canvas>,
    pub s: Map<String, Value>,
    pub gen: u64,
}

#[derive(Clone, PartialEq)]
pub struct NdiCfg {
    pub name: String,
    /// frames a second as NDI® expects them: numerator / denominator (60000/1001 = 59.94)
    pub n: i32,
    pub d: i32,
    pub idle: bool,
}

#[derive(Clone, PartialEq)]
pub struct ShCfg {
    pub name: String,
    pub fps: f64,
    pub idle: bool,
    /// graphics card: -1 automatic, else its place in the list
    pub gpu: i32,
}

/// what the status lines show (written by the thread, read by the window once a second)
#[derive(Clone, Default)]
pub struct Stat {
    pub fps: u32,
    pub sh_fps: u32,
    pub w: u32,
    pub h: u32,
    pub sources: usize,
    pub render_ms: f64,
    pub send_ms: f64,
    pub sh_send_ms: f64,
    pub still: bool,
    pub ndi_err: Option<String>,
    pub sh_err: Option<String>,
    pub sh_name: String,
    pub sh_gpu: String,
}

#[derive(Default)]
struct Shared {
    snap: Mutex<Option<Arc<Snap>>>,
    ndi: Mutex<Option<NdiCfg>>,
    sh: Mutex<Option<ShCfg>>,
    stat: Mutex<Stat>,
    running: AtomicBool,
}

fn sh() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(Shared::default)
}

/// the window's copy of the canvases changed (call after every change while an output runs)
pub fn update(cvs: &[Canvas], s: &Map<String, Value>) {
    if !on() {
        return;
    }
    let mut g = sh().snap.lock().unwrap();
    let gen = g.as_ref().map(|x| x.gen + 1).unwrap_or(1);
    *g = Some(Arc::new(Snap {
        cvs: cvs.to_vec(),
        s: s.clone(),
        gen,
    }));
}

pub fn on() -> bool {
    ndi_on() || sh_on()
}
pub fn ndi_on() -> bool {
    sh().ndi.lock().unwrap().is_some()
}
pub fn sh_on() -> bool {
    sh().sh.lock().unwrap().is_some()
}
pub fn stat() -> Stat {
    sh().stat.lock().unwrap().clone()
}

/// NDI® frame rates: "59.94" -> (60000, 1001)
pub fn ndi_rate(v: &str) -> (i32, i32) {
    match v.trim() {
        "59.94" => (60000, 1001),
        "50" => (50000, 1000),
        "30" => (30000, 1000),
        "29.97" => (30000, 1001),
        "25" => (25000, 1000),
        _ => (60000, 1000),
    }
}

/// starts NDI® (loading the runtime first, so a missing runtime is said at once), changes its settings while it runs,
/// or stops it (None)
pub fn set_ndi(
    c: Option<NdiCfg>,
    cvs: &[Canvas],
    s: &Map<String, Value>,
) -> Result<String, String> {
    let from = match &c {
        Some(_) => ndi::load()?.from.clone(),
        None => String::new(),
    };
    let was = on();
    *sh().ndi.lock().unwrap() = c;
    sh().stat.lock().unwrap().ndi_err = None;
    if !was {
        update(cvs, s);
    }
    start();
    Ok(from)
}

/// starts Spout / Syphon, changes its settings while it runs, or stops it (None)
pub fn set_sh(c: Option<ShCfg>, cvs: &[Canvas], s: &Map<String, Value>) -> Result<(), String> {
    #[cfg(windows)]
    if c.is_some() {
        spout::load()?;
    }
    #[cfg(target_os = "macos")]
    if c.is_some() {
        syphon::load()?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    if c.is_some() {
        return Err(sh_missing().into());
    }
    let was = on();
    *sh().sh.lock().unwrap() = c;
    sh().stat.lock().unwrap().sh_err = None;
    if !was {
        update(cvs, s);
    }
    start();
    Ok(())
}

/// why Spout / Syphon cannot run here
pub fn sh_missing() -> &'static str {
    if cfg!(windows) {
        ""
    } else if cfg!(target_os = "macos") {
        ""
    } else {
        "Spout and Syphon are only on Windows and Mac."
    }
}

fn start() {
    if !on() || sh().running.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Err(e) = std::thread::Builder::new()
        .name("outputs".into())
        .spawn(run)
    {
        sh().running.store(false, Ordering::SeqCst);
        crate::files::log(&format!("output thread did not start: {e}"));
    }
}

/// one canvas as the thread draws it
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct Cv {
    gen: u64,
    /// the walls being built when last set up
    bsig: u64,
    anim: Option<tilesmith_render::Anim>,
    still: Option<tilesmith_render::tiny_skia::Pixmap>,
    key: i64,
    /// the picture changed since NDI® / Spout last sent it
    ndi_new: bool,
    sh_new: bool,
    ndi_at: Option<Instant>,
    sh_at: Option<Instant>,
}

#[cfg_attr(
    not(any(windows, target_os = "macos")),
    allow(unused_mut, unused_variables, unused_assignments)
)]
fn run() {
    crate::files::log("outputs: thread started");
    let mut cvs: Vec<Cv> = vec![];
    let mut ndi_tx: Vec<Option<ndi::Sender>> = vec![];
    #[cfg(any(windows, target_os = "macos"))]
    let mut sp: Vec<Option<shk::Sender>> = vec![];
    let (mut n_ndi, mut n_sh, mut t_stat) = (0u32, 0u32, Instant::now());
    let (mut r_ms, mut s_ms, mut sh_ms) = (0.0f64, 0.0f64, 0.0f64);
    let mut next = Instant::now();
    let mut last_ndi: Option<NdiCfg> = None;
    let mut last_sh: Option<ShCfg> = None;
    loop {
        let nc = sh().ndi.lock().unwrap().clone();
        let sc = sh().sh.lock().unwrap().clone();
        if nc.is_none() && sc.is_none() {
            break;
        }
        // a new NDI® name: the sources start again under it
        if nc.as_ref().map(|c| &c.name) != last_ndi.as_ref().map(|c| &c.name) {
            ndi_tx.clear();
        }
        last_ndi = nc.clone();
        #[cfg(any(windows, target_os = "macos"))]
        if sc.as_ref().map(|c| (&c.name, c.gpu)) != last_sh.as_ref().map(|c| (&c.name, c.gpu)) {
            sp.clear();
        }
        last_sh = sc.clone();
        let rate = match (&nc, &sc) {
            (Some(n), _) => n.n as f64 / n.d as f64,
            (None, Some(s)) => s.fps,
            _ => 60.0,
        };
        let Some(snap) = sh().snap.lock().unwrap().clone() else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let t = crate::clock();
        let nc_ = snap.cvs.len();
        cvs.truncate(nc_);
        while cvs.len() < nc_ {
            cvs.push(Cv {
                gen: 0,
                bsig: 0,
                anim: None,
                still: None,
                key: i64::MIN,
                ndi_new: true,
                sh_new: true,
                ndi_at: None,
                sh_at: None,
            });
        }
        ndi_tx.resize_with(nc_, || None);
        #[cfg(any(windows, target_os = "macos"))]
        sp.resize_with(nc_, || None);
        let mut moving = false;
        let (mut w0, mut h0) = (0, 0);
        for (i, c) in snap.cvs.iter().enumerate() {
            if c.cw < 16 || c.ch < 16 {
                continue;
            }
            // draw: again after a change, the moving walls when their pattern moved on
            let t0 = Instant::now();
            let cv = &mut cvs[i];
            let kind = tilesmith_render::anim_kind(c, &snap.s, i, t);
            moving |= kind > 0;
            let k = match kind {
                0 => 0,
                1 => tilesmith_render::step_key(c, t),
                _ => (t * 1000.0) as i64,
            };
            let bsig = tilesmith_render::sig(c, &snap.s, i, t);
            // walls starting or finishing during the build: set up again beside the frames
            if cv.gen == snap.gen && cv.bsig != bsig && tilesmith_render::build::playing() {
                if let Some(a) = cv.anim.as_mut() {
                    a.renew(c, &snap.s, t);
                    cv.bsig = bsig;
                }
            }
            if cv.anim.as_ref().is_some_and(|a| a.dead()) {
                cv.bsig = 0;
                cv.gen = cv.gen.wrapping_sub(1);
            }
            if cv.gen != snap.gen || cv.bsig != bsig {
                cv.gen = snap.gen;
                cv.bsig = bsig;
                cv.anim = tilesmith_render::Anim::new(c, &snap.s, i, t);
                cv.still = if cv.anim.is_none() {
                    Some(tilesmith_render::render_at(c, &snap.s, i, t))
                } else {
                    None
                };
                cv.key = k;
                cv.ndi_new = true;
                cv.sh_new = true;
            } else if kind > 0 && k != cv.key {
                cv.key = k;
                if let Some(a) = cv.anim.as_mut() {
                    a.step(c, &snap.s, t);
                }
                cv.ndi_new = true;
                cv.sh_new = true;
            }
            r_ms = r_ms * 0.9 + t0.elapsed().as_secs_f64() * 100.0;
            let Some(pm) = cv.anim.as_ref().map(|a| &a.frame).or(cv.still.as_ref()) else {
                continue;
            };
            let (w, h) = (pm.width(), pm.height());
            if i == 0 {
                (w0, h0) = (w, h);
            }
            // NDI®: a still picture is sent about 4 times a second with Save CPU on
            if let Some(n) = &nc {
                let due = cv.ndi_new
                    || !n.idle
                    || cv
                        .ndi_at
                        .is_none_or(|a| a.elapsed() > Duration::from_millis(250));
                if due {
                    if ndi_tx[i].is_none() {
                        let name = if i == 0 {
                            n.name.clone()
                        } else {
                            format!("{} - {}", n.name, c.name)
                        };
                        match ndi::Sender::new(&name) {
                            Ok(s) => ndi_tx[i] = Some(s),
                            Err(e) => {
                                fail_ndi(&e);
                                break;
                            }
                        }
                    }
                    let t1 = Instant::now();
                    if let Some(x) = &ndi_tx[i] {
                        x.send(w, h, n.n, n.d, pm.data());
                    }
                    s_ms = s_ms * 0.9 + t1.elapsed().as_secs_f64() * 100.0;
                    cv.ndi_new = false;
                    cv.ndi_at = Some(Instant::now());
                    if i == 0 {
                        n_ndi += 1;
                    }
                }
            }
            #[cfg(any(windows, target_os = "macos"))]
            if let Some(s) = &sc {
                let due = cv.sh_new
                    || !s.idle
                    || cv
                        .sh_at
                        .is_none_or(|a| a.elapsed() > Duration::from_millis(250));
                if due {
                    if sp[i].is_none() {
                        let name = if i == 0 {
                            s.name.clone()
                        } else {
                            format!("{} - {}", s.name, c.name)
                        };
                        match shk::Sender::new(&name, s.gpu) {
                            Ok(x) => {
                                if i == 0 {
                                    let mut st = sh().stat.lock().unwrap();
                                    st.sh_name = x.name.clone();
                                    st.sh_gpu = x.gpu.clone();
                                }
                                sp[i] = Some(x)
                            }
                            Err(e) => {
                                fail_sh(&e);
                                break;
                            }
                        }
                    }
                    let t1 = Instant::now();
                    if let Some(x) = sp[i].as_mut() {
                        if !x.send(w, h, pm.data()) {
                            continue;
                        }
                    }
                    sh_ms = sh_ms * 0.9 + t1.elapsed().as_secs_f64() * 100.0;
                    cv.sh_new = false;
                    cv.sh_at = Some(Instant::now());
                    if i == 0 {
                        n_sh += 1;
                    }
                }
            }
        }
        if t_stat.elapsed() >= Duration::from_secs(1) {
            let dt = t_stat.elapsed().as_secs_f64();
            let mut st = sh().stat.lock().unwrap();
            st.fps = (n_ndi as f64 / dt).round() as u32;
            st.sh_fps = (n_sh as f64 / dt).round() as u32;
            st.w = w0;
            st.h = h0;
            st.sources = snap.cvs.len();
            st.render_ms = r_ms / 10.0;
            st.send_ms = s_ms / 10.0;
            st.sh_send_ms = sh_ms / 10.0;
            st.still = !moving;
            (n_ndi, n_sh, t_stat) = (0, 0, Instant::now());
        }
        // the next frame is due one frame after the last was due (catching up without bursts if it fell behind)
        let step = Duration::from_secs_f64(1.0 / rate.max(1.0));
        next += step;
        let now = Instant::now();
        if next + step < now {
            next = now;
        }
        if next > now {
            std::thread::sleep(next - now);
        }
    }
    drop(ndi_tx);
    #[cfg(any(windows, target_os = "macos"))]
    drop(sp);
    sh().running.store(false, Ordering::SeqCst);
    crate::files::log("outputs: thread stopped");
    // turned on again while stopping
    start();
}

fn fail_ndi(e: &str) {
    crate::files::log(&format!("NDI® error: {e}"));
    *sh().ndi.lock().unwrap() = None;
    sh().stat.lock().unwrap().ndi_err = Some(e.into());
}

#[allow(dead_code)]
fn fail_sh(e: &str) {
    crate::files::log(&format!("Spout error: {e}"));
    *sh().sh.lock().unwrap() = None;
    sh().stat.lock().unwrap().sh_err = Some(e.into());
}

#[cfg(windows)]
use spout as shk;
#[cfg(target_os = "macos")]
use syphon as shk;

/// the NDI® runtime, loaded when NDI® first starts (from TileSmith's add-ons folder, an installed NDI® Runtime or NDI®
/// Tools, or next to the app)
pub mod ndi {
    use libloading::Library;
    use std::ffi::{c_char, c_void, CString};
    use std::path::PathBuf;
    use std::sync::OnceLock;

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

    const RGBX: u32 = u32::from_le_bytes(*b"RGBX");
    pub const NAME: &str = if cfg!(target_os = "windows") {
        "Processing.NDI.Lib.x64.dll"
    } else if cfg!(target_os = "macos") {
        "libndi.dylib"
    } else {
        "libndi.so.6"
    };

    /// where to look, in order: next to the app, TileSmith's add-ons folder, then the installed runtime
    fn candidates() -> Vec<(PathBuf, &'static str)> {
        let mut c: Vec<(PathBuf, &'static str)> = vec![];
        if let Ok(e) = std::env::current_exe() {
            if let Some(d) = e.parent() {
                c.push((d.join("ndi").join(NAME), "NDI® runtime next to TileSmith"));
                c.push((d.join(NAME), "NDI® runtime next to TileSmith"));
            }
        }
        if let Some(d) = crate::files::addon_dir() {
            c.push((
                d.join("ndi").join(NAME),
                "NDI® runtime in TileSmith's add-ons",
            ));
            c.push((d.join(NAME), "NDI® runtime in TileSmith's add-ons"));
        }
        let mut env: Vec<(String, String)> = std::env::vars()
            .filter(|(k, _)| k.to_uppercase().starts_with("NDI_RUNTIME_DIR_V"))
            .collect();
        env.sort();
        env.reverse();
        for (_, v) in env {
            c.push((PathBuf::from(&v).join(NAME), "installed NDI® Runtime"));
            if cfg!(target_os = "linux") {
                c.push((
                    PathBuf::from(&v).join("libndi.so"),
                    "installed NDI® Runtime",
                ));
            }
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let dirs: Vec<String> = if cfg!(target_os = "macos") {
            vec![
                "/usr/local/lib".into(),
                "/opt/homebrew/lib".into(),
                "/Library/NDI SDK for Apple/lib/macOS".into(),
                "/Library/NDI/lib".into(),
                "/Applications/NDI Video Monitor.app/Contents/Frameworks".into(),
            ]
        } else if cfg!(target_os = "linux") {
            vec![
                "/usr/local/lib".into(),
                "/usr/lib".into(),
                "/usr/lib/x86_64-linux-gnu".into(),
                "/usr/lib/aarch64-linux-gnu".into(),
                "/usr/lib64".into(),
                "/opt/ndi/lib".into(),
                format!("{home}/.local/lib"),
            ]
        } else {
            vec![]
        };
        for d in dirs {
            c.push((PathBuf::from(&d).join(NAME), "installed NDI® Runtime"));
            if cfg!(target_os = "linux") {
                c.push((
                    PathBuf::from(&d).join("libndi.so"),
                    "installed NDI® Runtime",
                ));
            }
        }
        if cfg!(target_os = "windows") {
            for base in ["ProgramFiles", "ProgramW6432"]
                .iter()
                .filter_map(|k| std::env::var(k).ok())
            {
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

    static LIB: OnceLock<Lib> = OnceLock::new();

    /// the NDI® runtime TileSmith would use and where it comes from, without loading it (the Info window's Add-ons)
    pub fn find() -> Option<(PathBuf, &'static str)> {
        if let Some(l) = LIB.get() {
            return Some((
                PathBuf::new(),
                if l.from.contains("next to") {
                    "next to TileSmith"
                } else {
                    "installed"
                },
            ));
        }
        candidates().into_iter().find(|(f, _)| f.is_file())
    }

    pub fn load() -> Result<&'static Lib, String> {
        if let Some(l) = LIB.get() {
            return Ok(l);
        }
        let mut last = String::new();
        for (f, from) in candidates() {
            if !f.exists() {
                continue;
            }
            match unsafe { open(&f, from) } {
                Ok(l) => {
                    crate::files::log(&format!("NDI® runtime loaded: {}", f.display()));
                    return Ok(LIB.get_or_init(|| l));
                }
                Err(e) => last = e,
            }
        }
        Err(format!(
            "NDI® runtime not found or failed to load ({NAME}). Install the free NDI® Tools or NDI® Runtime from ndi.video, then press Start NDI® again.{}",
            if last.is_empty() { String::new() } else { format!(" {last}") }
        ))
    }

    unsafe fn open(f: &PathBuf, from: &str) -> Result<Lib, String> {
        let lib = Library::new(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let init: FnInit = *lib
            .get::<FnInit>(b"NDIlib_initialize\0")
            .map_err(|e| e.to_string())?;
        let create: FnCreate = *lib
            .get::<FnCreate>(b"NDIlib_send_create\0")
            .map_err(|e| e.to_string())?;
        let send: FnSend = *lib
            .get::<FnSend>(b"NDIlib_send_send_video_v2\0")
            .map_err(|e| e.to_string())?;
        let destroy: FnDestroy = *lib
            .get::<FnDestroy>(b"NDIlib_send_destroy\0")
            .map_err(|e| e.to_string())?;
        if !init() {
            return Err("NDI® could not start (this CPU may not be supported)".into());
        }
        Ok(Lib {
            _lib: lib,
            create,
            send,
            destroy,
            from: from.into(),
        })
    }

    /// one NDI® source; it stops when dropped
    pub struct Sender {
        inst: *mut c_void,
    }
    unsafe impl Send for Sender {}

    impl Sender {
        pub fn new(name: &str) -> Result<Sender, String> {
            let l = load()?;
            let n = CString::new(name.replace('\0', "")).map_err(|e| e.to_string())?;
            let o = SendCreate {
                p_ndi_name: n.as_ptr(),
                p_groups: std::ptr::null(),
                clock_video: false,
                clock_audio: false,
            };
            let inst = unsafe { (l.create)(&o) };
            if inst.is_null() {
                return Err(format!("Could not create the NDI® source {name}"));
            }
            crate::files::log(&format!("NDI® source started: {name}"));
            Ok(Sender { inst })
        }

        /// sends one RGBA frame (the alpha byte is ignored); NDI® is done with the pixels when this returns
        pub fn send(&self, w: u32, h: u32, n: i32, d: i32, data: &[u8]) {
            let Some(l) = LIB.get() else { return };
            if data.len() < (w * h * 4) as usize {
                return;
            }
            let f = VideoFrameV2 {
                xres: w as i32,
                yres: h as i32,
                four_cc: RGBX,
                frame_rate_n: n,
                frame_rate_d: d.max(1),
                picture_aspect_ratio: w as f32 / h as f32,
                frame_format_type: 1,
                timecode: i64::MAX,
                p_data: data.as_ptr(),
                line_stride_in_bytes: (w * 4) as i32,
                p_metadata: std::ptr::null(),
                timestamp: 0,
            };
            unsafe { (l.send)(self.inst, &f) };
        }
    }

    impl Drop for Sender {
        fn drop(&mut self) {
            if let Some(l) = LIB.get() {
                unsafe { (l.destroy)(self.inst) };
            }
        }
    }
}

/// Spout (Windows): SpoutDX.dll from the Spout SDK, built into the app. SpoutDX is a C++ class: its methods are
/// exported under their decorated names and take the object as their first argument (one calling convention on x64).
/// A sender is only used on the output thread (DirectX 11 is not shared between threads).
#[cfg(windows)]
pub mod spout {
    use libloading::Library;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::OnceLock;

    static DLL: &[u8] = include_bytes!("../../../tilesmith-desktop/bin/spout/SpoutDX.dll");

    type Obj = *mut c_void;
    pub struct Lib {
        _lib: Library,
        ctor: unsafe extern "C" fn(Obj) -> Obj,
        set_name: unsafe extern "C" fn(Obj, *const c_char) -> bool,
        set_format: unsafe extern "C" fn(Obj, i32),
        send: unsafe extern "C" fn(Obj, *const u8, u32, u32, u32) -> bool,
        release: unsafe extern "C" fn(Obj),
        get_name: unsafe extern "C" fn(Obj) -> *const c_char,
        open: unsafe extern "C" fn(Obj, *mut c_void) -> bool,
        close: unsafe extern "C" fn(Obj),
        device: unsafe extern "C" fn(Obj) -> *mut c_void,
        num_adapters: unsafe extern "C" fn(Obj) -> i32,
        adapter_name: unsafe extern "C" fn(Obj, i32, *mut c_char, i32) -> bool,
        get_adapter: unsafe extern "C" fn(Obj) -> i32,
        set_adapter: unsafe extern "C" fn(Obj, i32) -> bool,
        set_preferred: unsafe extern "C" fn(Obj, i32) -> bool,
    }
    unsafe impl Send for Lib {}
    unsafe impl Sync for Lib {}

    static LIB: OnceLock<Lib> = OnceLock::new();

    pub fn load() -> Result<&'static Lib, String> {
        if let Some(l) = LIB.get() {
            return Ok(l);
        }
        let dir = crate::files::addon_dir()
            .ok_or("no settings folder")?
            .join("spout");
        let f = dir.join("SpoutDX.dll");
        if std::fs::metadata(&f).map(|m| m.len() as usize).ok() != Some(DLL.len()) {
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            std::fs::write(&f, DLL).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        let l = unsafe {
            let lib = Library::new(&f)
                .map_err(|e| format!("SpoutDX.dll failed to load ({}). {e}", f.display()))?;
            macro_rules! f {
                ($n:literal) => {
                    *lib.get(concat!($n, "\0").as_bytes())
                        .map_err(|e| format!("SpoutDX.dll: {} {e}", $n))?
                };
            }
            Lib {
                ctor: f!("??0spoutDX@@QEAA@XZ"),
                set_name: f!("?SetSenderName@spoutDX@@QEAA_NPEBD@Z"),
                set_format: f!("?SetSenderFormat@spoutDX@@QEAAXW4DXGI_FORMAT@@@Z"),
                send: f!("?SendImage@spoutDX@@QEAA_NPEBEIII@Z"),
                release: f!("?ReleaseSender@spoutDX@@QEAAXXZ"),
                get_name: f!("?GetName@spoutDX@@QEAAPEBDXZ"),
                open: f!("?OpenDirectX11@spoutDX@@QEAA_NPEAUID3D11Device@@@Z"),
                close: f!("?CloseDirectX11@spoutDX@@QEAAXXZ"),
                device: f!("?GetDX11Device@spoutDX@@QEAAPEAUID3D11Device@@XZ"),
                num_adapters: f!("?GetNumAdapters@spoutDX@@QEAAHXZ"),
                adapter_name: f!("?GetAdapterName@spoutDX@@QEAA_NHPEADH@Z"),
                get_adapter: f!("?GetAdapter@spoutDX@@QEAAHXZ"),
                set_adapter: f!("?SetAdapter@spoutDX@@QEAA_NH@Z"),
                set_preferred: f!("?SetPreferredAdapter@spoutDX@@QEAA_NH@Z"),
                _lib: lib,
            }
        };
        crate::files::log(&format!("Spout loaded: {}", f.display()));
        Ok(LIB.get_or_init(|| l))
    }

    /// a SpoutDX object: zeroed memory far larger than the class needs (as in today's app)
    fn new_obj(l: &Lib) -> Obj {
        let lay = std::alloc::Layout::from_size_align(1 << 20, 16).unwrap();
        let p = unsafe { std::alloc::alloc_zeroed(lay) } as Obj;
        if !p.is_null() {
            unsafe { (l.ctor)(p) };
        }
        p
    }

    fn cstr(buf: &[u8]) -> String {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).trim().to_string()
    }

    fn names(l: &Lib, o: Obj) -> Vec<(i32, String)> {
        let mut r: Vec<(i32, String)> = vec![];
        for i in 0..unsafe { (l.num_adapters)(o) }.max(0) {
            let mut b = [0u8; 256];
            if !unsafe { (l.adapter_name)(o, i, b.as_mut_ptr() as *mut c_char, 256) } {
                continue;
            }
            let mut t = cstr(&b);
            if t.is_empty() {
                t = format!("Graphics card {}", i + 1);
            }
            if r.iter().any(|x| x.1 == t) {
                t = format!("{t} ({})", i + 1);
            }
            r.push((i, t));
        }
        r
    }

    /// the graphics cards Spout can share on (Spout options › Graphics card)
    pub fn gpus() -> Vec<String> {
        static G: OnceLock<Vec<String>> = OnceLock::new();
        G.get_or_init(|| {
            let Ok(l) = load() else { return vec![] };
            let o = new_obj(l);
            if o.is_null() {
                return vec![];
            }
            names(l, o).into_iter().map(|x| x.1).collect()
        })
        .clone()
    }

    pub struct Sender {
        o: Obj,
        pub name: String,
        pub gpu: String,
    }

    impl Sender {
        /// a sender on graphics card `gpu` (its place in gpus(), -1 = automatic: the high-performance card, else the
        /// first one that is not Intel or Microsoft)
        pub fn new(name: &str, gpu: i32) -> Result<Sender, String> {
            let l = load()?;
            let o = new_obj(l);
            if o.is_null() {
                return Err("Not enough memory for the Spout sender".into());
            }
            unsafe {
                let list = names(l, o);
                let mut ok = false;
                if gpu >= 0 {
                    if let Some((i, _)) = list.get(gpu as usize) {
                        ok = (l.set_adapter)(o, *i);
                    }
                }
                if !ok && !(l.set_preferred)(o, 2) {
                    if let Some((i, _)) = list.iter().find(|n| {
                        let n = n.1.to_lowercase();
                        !n.contains("intel") && !n.contains("microsoft")
                    }) {
                        (l.set_adapter)(o, *i);
                    }
                }
                (l.open)(o, std::ptr::null_mut());
                if (l.device)(o).is_null() {
                    return Err("Spout could not start DirectX 11 on the graphics card. Update the graphics driver, or pick another card under Spout options › Graphics card.".into());
                }
                (l.set_format)(o, 28); // DXGI_FORMAT_R8G8B8A8_UNORM, the canvas byte order
                let n = CString::new(name.replace('\0', "")).map_err(|e| e.to_string())?;
                (l.set_name)(o, n.as_ptr());
                let mut b = [0u8; 256];
                let g = if (l.adapter_name)(
                    o,
                    (l.get_adapter)(o),
                    b.as_mut_ptr() as *mut c_char,
                    256,
                ) {
                    cstr(&b)
                } else {
                    String::new()
                };
                let p = (l.get_name)(o);
                let real = if p.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                };
                crate::files::log(&format!("Spout sender started: {name} on {g}"));
                Ok(Sender {
                    o,
                    name: if real.is_empty() { name.into() } else { real },
                    gpu: g,
                })
            }
        }

        pub fn send(&self, w: u32, h: u32, px: &[u8]) -> bool {
            let Some(l) = LIB.get() else { return false };
            if px.len() < (w * h * 4) as usize {
                return false;
            }
            unsafe { (l.send)(self.o, px.as_ptr(), w, h, 0) }
        }
    }

    impl Drop for Sender {
        fn drop(&mut self) {
            if let Some(l) = LIB.get() {
                unsafe {
                    (l.release)(self.o);
                    (l.close)(self.o);
                }
            }
            // the object's memory is kept (as in today's app), so a late call from the DLL never lands in freed memory
        }
    }
}

/// Syphon (Mac): Syphon.framework (BSD licence) is built into the app and written to TileSmith's add-ons folder the
/// first time Syphon starts. Each frame is copied into a Metal texture and published by a SyphonMetalServer; nothing is
/// sent while no app is receiving (Syphon's hasClients), as in today's app.
#[cfg(any(target_os = "macos", ts_check_syphon))]
pub mod syphon {
    use std::ffi::{c_char, c_void, CString};
    use std::sync::OnceLock;

    #[cfg(target_os = "macos")]
    static FW: &[u8] = include_bytes!(
        "../../../tilesmith-desktop/bin/mac/syphon/Frameworks/Syphon.framework/Versions/A/Syphon"
    );
    #[cfg(not(target_os = "macos"))]
    static FW: &[u8] = &[];

    type Id = *mut c_void;
    type Sel = *const c_void;

    #[cfg_attr(target_os = "macos", link(name = "objc"))]
    extern "C" {
        fn objc_getClass(n: *const c_char) -> Id;
        fn sel_registerName(n: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(p: *mut c_void);
    }
    #[cfg_attr(target_os = "macos", link(name = "Metal", kind = "framework"))]
    extern "C" {
        fn MTLCreateSystemDefaultDevice() -> Id;
    }
    #[cfg_attr(target_os = "macos", link(name = "Foundation", kind = "framework"))]
    extern "C" {}

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Region {
        x: usize,
        y: usize,
        z: usize,
        w: usize,
        h: usize,
        d: usize,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    fn sel(n: &str) -> Sel {
        let c = CString::new(n).unwrap();
        unsafe { sel_registerName(c.as_ptr()) }
    }
    fn class(n: &str) -> Id {
        let c = CString::new(n).unwrap();
        unsafe { objc_getClass(c.as_ptr()) }
    }
    // objc_msgSend called with the exact types of each method (needed on Apple silicon)
    unsafe fn m0(o: Id, s: &str) -> Id {
        let f: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
        f(o, sel(s))
    }
    unsafe fn m_bool(o: Id, s: &str) -> bool {
        let f: unsafe extern "C" fn(Id, Sel) -> i8 = std::mem::transmute(objc_msgSend as *const ());
        f(o, sel(s)) != 0
    }
    unsafe fn m1(o: Id, s: &str, a: Id) -> Id {
        let f: unsafe extern "C" fn(Id, Sel, Id) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f(o, sel(s), a)
    }
    unsafe fn nsstring(t: &str) -> Id {
        let c = CString::new(t.replace('\0', "")).unwrap_or_default();
        let f: unsafe extern "C" fn(Id, Sel, *const c_char) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        f(class("NSString"), sel("stringWithUTF8String:"), c.as_ptr())
    }

    struct Lib;
    static LIB: OnceLock<Result<Lib, String>> = OnceLock::new();

    pub fn load() -> Result<(), String> {
        LIB.get_or_init(|| {
            if FW.is_empty() {
                return Err("Syphon is not built into this copy of TileSmith.".into());
            }
            let dir = crate::files::addon_dir()
                .ok_or("no settings folder")?
                .join("syphon");
            let f = dir.join("Syphon");
            if std::fs::metadata(&f).map(|m| m.len() as usize).ok() != Some(FW.len()) {
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                std::fs::write(&f, FW).map_err(|e| format!("{}: {e}", f.display()))?;
            }
            let l = unsafe { libloading::Library::new(&f) }
                .map_err(|e| format!("Syphon.framework failed to load ({}). {e}", f.display()))?;
            // the classes stay registered for the whole session
            std::mem::forget(l);
            if class("SyphonMetalServer").is_null() {
                return Err("Syphon.framework has no SyphonMetalServer (too old?)".into());
            }
            crate::files::log(&format!("Syphon loaded: {}", f.display()));
            Ok(Lib)
        })
        .as_ref()
        .map(|_| ())
        .map_err(|e| e.clone())
    }

    pub fn gpus() -> Vec<String> {
        vec![]
    }

    pub struct Sender {
        dev: Id,
        queue: Id,
        srv: Id,
        tex: Id,
        tw: u32,
        th: u32,
        pub name: String,
        pub gpu: String,
    }

    impl Sender {
        pub fn new(name: &str, _gpu: i32) -> Result<Sender, String> {
            load()?;
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let dev = MTLCreateSystemDefaultDevice();
                if dev.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return Err("Syphon: this Mac has no Metal graphics device.".into());
                }
                let queue = m0(dev, "newCommandQueue");
                let alloc = m0(class("SyphonMetalServer"), "alloc");
                let f: unsafe extern "C" fn(Id, Sel, Id, Id, Id) -> Id =
                    std::mem::transmute(objc_msgSend as *const ());
                let srv = f(
                    alloc,
                    sel("initWithName:device:options:"),
                    nsstring(name),
                    dev,
                    std::ptr::null_mut(),
                );
                let gname = m0(dev, "name");
                let gpu = if gname.is_null() {
                    String::new()
                } else {
                    let p: *const c_char = {
                        let g: unsafe extern "C" fn(Id, Sel) -> *const c_char =
                            std::mem::transmute(objc_msgSend as *const ());
                        g(gname, sel("UTF8String"))
                    };
                    if p.is_null() {
                        String::new()
                    } else {
                        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                    }
                };
                objc_autoreleasePoolPop(pool);
                if srv.is_null() {
                    return Err("Syphon could not start the server.".into());
                }
                crate::files::log(&format!("Syphon server started: {name} on {gpu}"));
                Ok(Sender {
                    dev,
                    queue,
                    srv,
                    tex: std::ptr::null_mut(),
                    tw: 0,
                    th: 0,
                    name: name.into(),
                    gpu,
                })
            }
        }

        /// publishes one RGBA frame; false while no app is receiving (nothing is sent then)
        pub fn send(&mut self, w: u32, h: u32, px: &[u8]) -> bool {
            if px.len() < (w * h * 4) as usize {
                return false;
            }
            unsafe {
                if !m_bool(self.srv, "hasClients") {
                    return false;
                }
                let pool = objc_autoreleasePoolPush();
                if self.tex.is_null() || self.tw != w || self.th != h {
                    if !self.tex.is_null() {
                        m0(self.tex, "release");
                    }
                    // MTLPixelFormatRGBA8Unorm = 70: the canvas byte order
                    let f: unsafe extern "C" fn(Id, Sel, usize, usize, usize, i8) -> Id =
                        std::mem::transmute(objc_msgSend as *const ());
                    let desc = f(
                        class("MTLTextureDescriptor"),
                        sel("texture2DDescriptorWithPixelFormat:width:height:mipmapped:"),
                        70,
                        w as usize,
                        h as usize,
                        0,
                    );
                    self.tex = m1(self.dev, "newTextureWithDescriptor:", desc);
                    self.tw = w;
                    self.th = h;
                }
                if self.tex.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return false;
                }
                let rp: unsafe extern "C" fn(Id, Sel, Region, usize, *const u8, usize) =
                    std::mem::transmute(objc_msgSend as *const ());
                rp(
                    self.tex,
                    sel("replaceRegion:mipmapLevel:withBytes:bytesPerRow:"),
                    Region {
                        x: 0,
                        y: 0,
                        z: 0,
                        w: w as usize,
                        h: h as usize,
                        d: 1,
                    },
                    0,
                    px.as_ptr(),
                    (w * 4) as usize,
                );
                let cb = m0(self.queue, "commandBuffer");
                let pb: unsafe extern "C" fn(Id, Sel, Id, Id, Rect, i8) =
                    std::mem::transmute(objc_msgSend as *const ());
                pb(
                    self.srv,
                    sel("publishFrameTexture:onCommandBuffer:imageRegion:flipped:"),
                    self.tex,
                    cb,
                    Rect {
                        x: 0.0,
                        y: 0.0,
                        w: w as f64,
                        h: h as f64,
                    },
                    0,
                );
                m0(cb, "commit");
                objc_autoreleasePoolPop(pool);
                true
            }
        }
    }

    impl Drop for Sender {
        fn drop(&mut self) {
            unsafe {
                m0(self.srv, "stop");
                m0(self.srv, "release");
                if !self.tex.is_null() {
                    m0(self.tex, "release");
                }
                m0(self.queue, "release");
                m0(self.dev, "release");
            }
        }
    }
    unsafe impl Send for Sender {}
}
