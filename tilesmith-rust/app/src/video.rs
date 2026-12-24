//! Video export (Animation Options › Video export): frames are drawn one by one at 1/60 s steps (not in real time)
//! and piped as raw RGBA into ffmpeg, which writes the video into Videos/TileSmith (Movies/TileSmith on a Mac), so
//! nothing is dropped or doubled. ffmpeg comes from TileSmith's add-ons folder, next to the app, or the system
//! (TILESMITH_FFMPEG overrides), and must have the encoder of the chosen format.
//!
//! Phones have no ffmpeg: there the frames go to Android's own H.264 encoder (MediaCodec) and an MP4 file, which then
//! goes to Downloads/TileSmith and the share sheet, like any other saved file.
//!
//! The DVD logo loop is one perfect loop: the walls fully built, moving patterns and Scroll held still, so the last
//! frame flows into the first.
use serde_json::{Map, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tilesmith_core::project::Canvas;

/// the formats, as in today's app: (name, encoder, file type, note)
pub const FORMATS: [(&str, &str, &str, &str); 5] = [
    ("HAP (.mov)", "hap", "mov", "For media servers (Resolume, disguise, Millumin). Large files, very light to play back."),
    ("H.264 (.mp4)", "libx264", "mp4", "Plays almost anywhere and makes small files. Colour detail is shared between pairs of pixels (4:2:0), so single-pixel colour lines soften."),
    ("H.265 / HEVC (.mp4)", "libx265", "mp4", "Smaller than H.264 at the same quality; needs a newer player. 4:2:0 colour like H.264."),
    ("ProRes 422 HQ (.mov)", "prores_ks", "mov", "Editing master for Premiere, Final Cut, Resolve. Large files, 10-bit 4:2:2."),
    ("ProRes 4444 (.mov)", "prores_ks", "mov", "Highest-quality editing master with full colour on every pixel (4:4:4). Largest files."),
];

pub fn format(name: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    FORMATS.iter().copied().find(|f| f.0 == name).unwrap_or(FORMATS[0])
}

/// ffmpeg's settings for format `name`: everything padded to the size the codec needs (HAP: a multiple of 4, others:
/// even) and converted with the BT.709 matrix and tagged, so colours match the canvas in players and media servers
fn args(name: &str, hap: &str) -> Vec<String> {
    let vf = |m: u32, f: Option<&str>| {
        format!(
            "pad=ceil(iw/{m})*{m}:ceil(ih/{m})*{m}:0:0:black{}",
            f.map(|f| format!(",scale=out_color_matrix=bt709:out_range=tv,format={f}")).unwrap_or_default()
        )
    };
    let c709 = ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"];
    let mut a: Vec<String> = match format(name).1 {
        "hap" => vec!["-vf".into(), vf(4, None), "-c:v".into(), "hap".into(), "-format".into(), hap.into(), "-compressor".into(), "snappy".into(), "-chunks".into(), "4".into()],
        "libx264" => {
            let mut v: Vec<String> = vec!["-vf", &vf(2, Some("yuv420p")), "-c:v", "libx264", "-preset", "medium", "-crf", "16", "-profile:v", "high"].into_iter().map(String::from).collect();
            v.extend(c709.iter().map(|s| s.to_string()));
            v.extend(["-color_range", "tv", "-movflags", "+faststart"].map(String::from));
            v
        }
        "libx265" => {
            let mut v: Vec<String> = vec!["-vf", &vf(2, Some("yuv420p")), "-c:v", "libx265", "-preset", "medium", "-crf", "18", "-tag:v", "hvc1", "-x265-params", "log-level=error"].into_iter().map(String::from).collect();
            v.extend(c709.iter().map(|s| s.to_string()));
            v.extend(["-color_range", "tv", "-movflags", "+faststart"].map(String::from));
            v
        }
        _ => {
            let q = name.contains("4444");
            let mut v: Vec<String> = vec![
                "-vf".into(),
                vf(2, Some(if q { "yuva444p10le" } else { "yuv422p10le" })),
                "-c:v".into(),
                "prores_ks".into(),
                "-profile:v".into(),
                if q { "4444" } else { "3" }.into(),
                "-vendor".into(),
                "apl0".into(),
            ];
            v.extend(c709.iter().map(|s| s.to_string()));
            v
        }
    };
    a.push("-an".into());
    a
}

pub(crate) fn hide(c: &mut Command) -> &mut Command {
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

/// every place an ffmpeg can be: TILESMITH_FFMPEG, TileSmith's add-ons folder, next to the app, then the system's
fn candidates() -> Vec<PathBuf> {
    let x = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut c: Vec<PathBuf> = vec![];
    if let Ok(e) = std::env::var("TILESMITH_FFMPEG") {
        c.push(e.into());
    }
    if let Some(d) = crate::files::addon_dir() {
        c.push(d.join(x));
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
    }
    if cfg!(target_os = "macos") {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
            c.push(PathBuf::from(d).join(x));
        }
    }
    if let Some(p) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&p) {
            c.push(d.join(x));
        }
    }
    c
}

/// the ffmpeg video export would use, and whether it has the HAP encoder (the Info window's Add-ons): the first one
/// that runs, or the first with HAP when there is one
pub fn scan() -> Option<(PathBuf, bool)> {
    let mut first = None;
    for f in candidates() {
        if !f.is_file() {
            continue;
        }
        let Ok(o) = hide(Command::new(&f).args(["-hide_banner", "-encoders"])).stdin(Stdio::null()).stderr(Stdio::null()).output() else { continue };
        let list = String::from_utf8_lossy(&o.stdout);
        if list.trim().is_empty() {
            continue;
        }
        let hap = list.lines().any(|l| {
            let mut w = l.split_whitespace();
            matches!((w.next(), w.next()), (Some(f), Some("hap")) if f.starts_with('V'))
        });
        if hap {
            return Some((f, true));
        }
        first.get_or_insert((f, false));
    }
    first
}

/// the first ffmpeg that has video encoder `enc`
pub fn find(enc: &str) -> Option<PathBuf> {
    for f in candidates() {
        if !f.is_file() {
            continue;
        }
        let Ok(o) = hide(Command::new(&f).args(["-hide_banner", "-encoders"])).stdin(Stdio::null()).stderr(Stdio::null()).output() else { continue };
        let list = String::from_utf8_lossy(&o.stdout);
        if list.lines().any(|l| {
            let mut w = l.split_whitespace();
            matches!((w.next(), w.next()), (Some(f), Some(n)) if f.starts_with('V') && n == enc)
        }) {
            return Some(f);
        }
    }
    None
}

pub fn no_ffmpeg(fmt: &str, enc: &str) -> String {
    format!(
        "No ffmpeg with the {enc} encoder ({fmt}) found. {}",
        if cfg!(windows) {
            "Put a \"full\" ffmpeg.exe (gyan.dev) next to the app or in TileSmith's add-ons folder and try again."
        } else if cfg!(target_os = "macos") {
            "Install one (for example: brew install ffmpeg), then try again."
        } else {
            "Install ffmpeg with your package manager (for example: sudo apt install ffmpeg), then try again."
        }
    )
}

/// the export running in the background: its status line, and a flag to cancel it
#[derive(Default)]
pub struct Job {
    pub msg: Mutex<String>,
    pub cancel: AtomicBool,
    pub done: AtomicBool,
    /// the saved file, to show in its folder
    pub out: Mutex<Option<PathBuf>>,
}

fn job() -> &'static Mutex<Option<Arc<Job>>> {
    static J: OnceLock<Mutex<Option<Arc<Job>>>> = OnceLock::new();
    J.get_or_init(|| Mutex::new(None))
}

/// the export in progress (or the last one, with its final message)
pub fn current() -> Option<Arc<Job>> {
    job().lock().unwrap().clone()
}

pub fn busy() -> bool {
    current().is_some_and(|j| !j.done.load(Ordering::SeqCst))
}

/// what to export: the LED build and / or the DVD logo loop of these canvases
pub struct Req {
    pub led: bool,
    pub dvd: bool,
    pub cvs: Vec<(usize, Canvas)>,
    pub s: Map<String, Value>,
    pub fmt: String,
    pub hap: String,
    pub ff: PathBuf,
    /// the clock the still patterns are held at
    pub t0: f64,
}

/// starts the export in the background: per canvas the LED build video, then the DVD logo loop
pub fn start(r: Req) {
    let j = Arc::new(Job::default());
    *job().lock().unwrap() = Some(j.clone());
    std::thread::spawn(move || {
        let mut saved: Vec<PathBuf> = vec![];
        let many = r.cvs.len() > 1;
        for (cc, c) in &r.cvs {
            for (on, f) in [(r.led, led_video as fn(&Job, &Req, usize, &Canvas, bool) -> Result<PathBuf, String>), (r.dvd, dvd_loop)] {
                if !on || j.cancel.load(Ordering::SeqCst) {
                    continue;
                }
                match f(&j, &r, *cc, c, many) {
                    Ok(p) => saved.push(p),
                    Err(e) => {
                        *j.msg.lock().unwrap() = e;
                        j.done.store(true, Ordering::SeqCst);
                        return;
                    }
                }
            }
        }
        if j.cancel.load(Ordering::SeqCst) {
            *j.msg.lock().unwrap() = "Video export cancelled.".into();
        } else if let Some(p) = saved.last() {
            *j.msg.lock().unwrap() = if saved.len() == 1 {
                format!("Saved: {}", p.display())
            } else {
                format!("Saved {} videos in {}", saved.len(), p.parent().map(|d| d.display().to_string()).unwrap_or_default())
            };
            *j.out.lock().unwrap() = Some(p.clone());
        }
        j.done.store(true, Ordering::SeqCst);
    });
}

fn loop_len(s: &Map<String, Value>) -> u32 {
    s.get("dvdLoopLen").and_then(|v| v.as_f64()).unwrap_or(30.0).round().max(4.0) as u32
}

fn out_path(kind: &str, extra: &str, ext: &str, tag: &str) -> Result<PathBuf, String> {
    #[cfg(target_os = "android")]
    let d = crate::files::settings_dir().ok_or("no app folder")?.join("out");
    #[cfg(not(target_os = "android"))]
    let d = home().join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join("TileSmith");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let n = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let tag: String = tag.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    Ok(d.join(format!("tilesmith-{kind}{extra}-{n}{tag}.{ext}")))
}

/// ffmpeg reading raw RGBA frames of w x h on its input, writing `out`
#[cfg(not(target_os = "android"))]
struct Enc {
    pr: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    err: Arc<Mutex<String>>,
    out: PathBuf,
}

#[cfg(not(target_os = "android"))]
impl Enc {
    fn new(r: &Req, w: i64, h: i64, out: PathBuf) -> Result<Enc, String> {
        let mut cmd = Command::new(&r.ff);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-framerate", "60", "-i", "pipe:0"])
            .args(args(&r.fmt, &r.hap))
            .arg(&out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut pr = hide(&mut cmd).spawn().map_err(|e| format!("ffmpeg did not start: {e}"))?;
        let stdin = pr.stdin.take();
        // ffmpeg's messages, read alongside so it never blocks on a full pipe
        let err = Arc::new(Mutex::new(String::new()));
        if let Some(mut se) = pr.stderr.take() {
            let err = err.clone();
            std::thread::spawn(move || {
                let mut b = String::new();
                let _ = std::io::Read::read_to_string(&mut se, &mut b);
                *err.lock().unwrap() = b;
            });
        }
        Ok(Enc { pr, stdin, err, out })
    }
    fn put(&mut self, px: &[u8]) -> Result<(), String> {
        match self.stdin.as_mut() {
            Some(s) => s.write_all(px).map_err(|e| format!("ffmpeg stopped: {e} {}", tail(&self.err.lock().unwrap()))),
            None => Err("ffmpeg has no input".into()),
        }
    }
    /// waits for the file (cancelled or failed: stops ffmpeg and deletes it)
    fn finish(mut self, j: &Job, fail: Option<String>) -> Result<PathBuf, String> {
        drop(self.stdin.take());
        if j.cancel.load(Ordering::SeqCst) || fail.is_some() {
            let _ = self.pr.kill();
            let _ = self.pr.wait();
            let _ = std::fs::remove_file(&self.out);
            return match fail {
                Some(f) => Err(f),
                None => Ok(self.out),
            };
        }
        *j.msg.lock().unwrap() = "Finishing the encode…".into();
        let st = self.pr.wait().map_err(|e| e.to_string())?;
        // the reader thread finishes once ffmpeg has closed its messages
        std::thread::sleep(std::time::Duration::from_millis(50));
        if !st.success() {
            return Err(format!("Encoding failed: {}", tail(&self.err.lock().unwrap())));
        }
        crate::files::log(&format!("video export: saved {}", self.out.display()));
        Ok(self.out)
    }
}

/// one frame of canvas c at pattern clock t, through `anim` (set up again when the walls being built change)
fn frame(anim: &mut Option<(u64, tilesmith_render::Anim)>, c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> Vec<u8> {
    let sig = tilesmith_render::sig(c, s, cc, t);
    if let Some((k, a)) = anim.as_mut() {
        if *k == sig {
            a.step(c, s, t);
            return a.frame.data().to_vec();
        }
    }
    match tilesmith_render::Anim::new(c, s, cc, t) {
        Some(a) => {
            let d = a.frame.data().to_vec();
            *anim = Some((sig, a));
            d
        }
        None => {
            *anim = None;
            tilesmith_render::render_at(c, s, cc, t).data().to_vec()
        }
    }
}

/// the LED build video: the blank canvas for the intro, the build from the first tile, then the finished walls held
/// (patterns held still) for the final hold, like today's app records it, but drawn frame by frame
fn led_video(j: &Job, r: &Req, cc: usize, c: &Canvas, many: bool) -> Result<PathBuf, String> {
    use tilesmith_render::build;
    let num = |k: &str, d: f64| r.s.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
    let speed = num("speed", 1.0).clamp(0.05, 50.0);
    let (ni, nh) = ((num("vIntro", 5.0).max(0.0) * 60.0).round() as u64, (num("vHold", 10.0).max(0.0) * 60.0).round() as u64);
    let nb = (build::end_of(c, cc) / speed * 60.0).ceil() as u64 + 1;
    let n = ni + nb + nh;
    let (_, _, ext, _) = format(&r.fmt);
    let out = out_path("build", "", ext, &if many { format!("-{}", c.name) } else { String::new() })?;
    let (w, h) = (c.cw.max(1), c.ch.max(1));
    let mut enc = Enc::new(r, w, h, out)?;
    crate::files::log(&format!("video export: LED build {} frames, {w}x{h}, {} to {}", n, r.fmt, enc.out.display()));
    let name = if many { format!(" ({})", c.name) } else { String::new() };
    let mut fail = None;
    let mut anim = None;
    let blank = {
        let mut p = tilesmith_render::tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("canvas too big")?;
        p.fill(tilesmith_render::rgb("#050608"));
        p.data().to_vec()
    };
    let mut held: Option<Vec<u8>> = None;
    for i in 0..n {
        if j.cancel.load(Ordering::SeqCst) {
            break;
        }
        let px = if i < ni {
            blank.clone()
        } else if i < ni + nb {
            let k = (i - ni) as f64 / 60.0;
            build::set_time(Some(Some(k * speed)));
            frame(&mut anim, c, &r.s, cc, r.t0 + k)
        } else {
            match &held {
                Some(p) => p.clone(),
                None => {
                    build::set_time(Some(None));
                    let p = tilesmith_render::render_at(c, &r.s, cc, r.t0 + nb as f64 / 60.0).data().to_vec();
                    held = Some(p.clone());
                    p
                }
            }
        };
        if let Err(e) = enc.put(&px) {
            fail = Some(e);
            break;
        }
        if i % 6 == 0 {
            let ph = if i < ni { "blank intro" } else if i < ni + nb { "build" } else { "final hold" };
            *j.msg.lock().unwrap() = format!("Exporting LED build video{name}: {}% ({ph}, {i} of {n} frames). Click again to cancel.", i * 100 / n);
        }
    }
    build::set_time(None);
    enc.finish(j, fail)
}

fn dvd_loop(j: &Job, r: &Req, cc: usize, c: &Canvas, many: bool) -> Result<PathBuf, String> {
    let tl = loop_len(&r.s);
    let n = tl * 60;
    let (_, _, ext, _) = format(&r.fmt);
    let out = out_path("dvd-loop", &format!("-{tl}s"), ext, &if many { format!("-{}", c.name) } else { String::new() })?;
    let (w, h) = (c.cw.max(1), c.ch.max(1));
    let mut enc = Enc::new(r, w, h, out)?;
    crate::files::log(&format!("video export: DVD loop {tl} s, {w}x{h}, {} to {}", r.fmt, enc.out.display()));
    let name = if many { format!(" ({})", c.name) } else { String::new() };
    let mut fail = None;
    let mut anim = None;
    // the walls fully built
    tilesmith_render::build::set_time(Some(None));
    for i in 0..n {
        if j.cancel.load(Ordering::SeqCst) {
            break;
        }
        tilesmith_render::dvd::set_loop_time(Some(i as f64 / 60.0));
        let px = frame(&mut anim, c, &r.s, cc, r.t0);
        if let Err(e) = enc.put(&px) {
            fail = Some(e);
            break;
        }
        if i % 6 == 0 {
            *j.msg.lock().unwrap() = format!("Exporting perfect loop{name}: {}% ({i} of {n} frames). Click again to cancel.", i * 100 / n);
        }
    }
    tilesmith_render::dvd::set_loop_time(None);
    tilesmith_render::build::set_time(None);
    enc.finish(j, fail)
}

fn tail(s: &str) -> String {
    let t = s.trim();
    t.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect()
}

/// opens the folder with the saved video, the file selected where the system can (phones: the share sheet already
/// showed it)
#[allow(unused_variables)]
pub fn show_in_folder(p: &std::path::Path) {
    #[cfg(windows)]
    let _ = hide(&mut Command::new("explorer")).arg(format!("/select,{}", p.display())).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    let _ = Command::new("xdg-open").arg(p.parent().unwrap_or(p)).spawn();
}

/// Android's H.264 encoder (MediaCodec) and MP4 writer (MediaMuxer) taking raw RGBA frames of w x h, writing `out`.
/// The picture is padded to a multiple of 16 (black), turned into the encoder's YUV 4:2:0 layout (NV12, BT.601), and
/// 60 frames make one second, like the ffmpeg export.
#[cfg(target_os = "android")]
struct Enc {
    codec: *mut ndk_sys::AMediaCodec,
    mux: *mut ndk_sys::AMediaMuxer,
    _file: std::fs::File,
    track: Option<usize>,
    w: usize,
    h: usize,
    ew: usize,
    eh: usize,
    n: i64,
    nv: Vec<u8>,
    out: PathBuf,
}

// the encoder is only used from the export thread
#[cfg(target_os = "android")]
unsafe impl Send for Enc {}

#[cfg(target_os = "android")]
impl Enc {
    fn new(_: &Req, w: i64, h: i64, out: PathBuf) -> Result<Enc, String> {
        use ndk_sys::*;
        use std::os::fd::AsRawFd;
        let (w, h) = (w.max(2) as usize, h.max(2) as usize);
        let (ew, eh) = (w.div_ceil(16) * 16, h.div_ceil(16) * 16);
        // about 0.12 bits per pixel per frame, 4 to 40 Mbit/s, like today's phone app
        let rate = ((ew * eh) as f64 * 60.0 * 0.12).clamp(4e6, 4e7) as i32;
        unsafe {
            let f = AMediaFormat_new();
            AMediaFormat_setString(f, c"mime".as_ptr(), c"video/avc".as_ptr());
            AMediaFormat_setInt32(f, c"width".as_ptr(), ew as i32);
            AMediaFormat_setInt32(f, c"height".as_ptr(), eh as i32);
            // COLOR_FormatYUV420SemiPlanar
            AMediaFormat_setInt32(f, c"color-format".as_ptr(), 21);
            AMediaFormat_setInt32(f, c"bitrate".as_ptr(), rate);
            AMediaFormat_setInt32(f, c"frame-rate".as_ptr(), 60);
            AMediaFormat_setInt32(f, c"i-frame-interval".as_ptr(), 1);
            let codec = AMediaCodec_createEncoderByType(c"video/avc".as_ptr());
            if codec.is_null() {
                AMediaFormat_delete(f);
                return Err("This phone has no H.264 video encoder.".into());
            }
            let st = AMediaCodec_configure(codec, f, std::ptr::null_mut(), std::ptr::null_mut(), AMEDIACODEC_CONFIGURE_FLAG_ENCODE as u32);
            AMediaFormat_delete(f);
            if st != media_status_t::AMEDIA_OK || AMediaCodec_start(codec) != media_status_t::AMEDIA_OK {
                AMediaCodec_delete(codec);
                return Err(format!("This phone's video encoder cannot make a {ew} x {eh} video. Try a smaller canvas."));
            }
            let file = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            let mux = AMediaMuxer_new(file.as_raw_fd(), OutputFormat::AMEDIAMUXER_OUTPUT_FORMAT_MPEG_4);
            if mux.is_null() {
                AMediaCodec_stop(codec);
                AMediaCodec_delete(codec);
                return Err("Could not start the MP4 file.".into());
            }
            Ok(Enc { codec, mux, _file: file, track: None, w, h, ew, eh, n: 0, nv: vec![0; ew * eh * 3 / 2], out })
        }
    }
    /// RGBA (premultiplied, opaque canvas) -> NV12, BT.601 limited range
    fn to_nv12(&mut self, px: &[u8]) {
        let (w, h, ew, eh) = (self.w, self.h, self.ew, self.eh);
        let (y_p, uv_p) = self.nv.split_at_mut(ew * eh);
        y_p.fill(16);
        uv_p.fill(128);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let (r, g, b) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32);
                y_p[y * ew + x] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(0, 255) as u8;
            }
        }
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let (mut r, mut g, mut b, mut k) = (0, 0, 0, 0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < w && yy < h {
                        let i = (yy * w + xx) * 4;
                        r += px[i] as i32;
                        g += px[i + 1] as i32;
                        b += px[i + 2] as i32;
                        k += 1;
                    }
                }
                let (r, g, b) = (r / k, g / k, b / k);
                let o = (y / 2) * ew + x;
                uv_p[o] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
                uv_p[o + 1] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(0, 255) as u8;
            }
        }
    }
    /// takes what the encoder has finished and writes it to the file
    fn drain(&mut self, end: bool) -> Result<(), String> {
        use ndk_sys::*;
        let t0 = std::time::Instant::now();
        loop {
            let mut info = AMediaCodecBufferInfo { offset: 0, size: 0, presentationTimeUs: 0, flags: 0 };
            let o = unsafe { AMediaCodec_dequeueOutputBuffer(self.codec, &mut info, if end { 10_000 } else { 0 }) };
            if o >= 0 {
                let config = info.flags & 2 != 0;
                if !config && info.size > 0 {
                    if let Some(t) = self.track {
                        let mut sz = 0usize;
                        let buf = unsafe { AMediaCodec_getOutputBuffer(self.codec, o as usize, &mut sz) };
                        if !buf.is_null() {
                            unsafe { AMediaMuxer_writeSampleData(self.mux, t, buf, &info) };
                        }
                    }
                }
                unsafe { AMediaCodec_releaseOutputBuffer(self.codec, o as usize, false) };
                if info.flags & AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM as u32 != 0 {
                    return Ok(());
                }
            } else if o == AMEDIACODEC_INFO_OUTPUT_FORMAT_CHANGED as isize {
                unsafe {
                    let f = AMediaCodec_getOutputFormat(self.codec);
                    let t = AMediaMuxer_addTrack(self.mux, f);
                    AMediaFormat_delete(f);
                    if t < 0 || AMediaMuxer_start(self.mux) != media_status_t::AMEDIA_OK {
                        return Err("Could not start the MP4 file.".into());
                    }
                    self.track = Some(t as usize);
                }
            } else if o == AMEDIACODEC_INFO_TRY_AGAIN_LATER as isize {
                if !end {
                    return Ok(());
                }
                if t0.elapsed().as_secs() > 10 {
                    return Err("The video encoder stopped answering.".into());
                }
            }
        }
    }
    fn put(&mut self, px: &[u8]) -> Result<(), String> {
        use ndk_sys::*;
        self.to_nv12(px);
        let t0 = std::time::Instant::now();
        let idx = loop {
            let i = unsafe { AMediaCodec_dequeueInputBuffer(self.codec, 5_000) };
            if i >= 0 {
                break i as usize;
            }
            self.drain(false)?;
            if t0.elapsed().as_secs() > 10 {
                return Err("The video encoder stopped answering.".into());
            }
        };
        let mut sz = 0usize;
        let buf = unsafe { AMediaCodec_getInputBuffer(self.codec, idx, &mut sz) };
        if buf.is_null() {
            return Err("The video encoder gave no input buffer.".into());
        }
        let n = sz.min(self.nv.len());
        unsafe {
            std::ptr::copy_nonoverlapping(self.nv.as_ptr(), buf, n);
            AMediaCodec_queueInputBuffer(self.codec, idx, 0, n, (self.n * 1_000_000 / 60) as u64, 0);
        }
        self.n += 1;
        self.drain(false)
    }
    fn close(&mut self) {
        unsafe {
            if self.track.is_some() {
                ndk_sys::AMediaMuxer_stop(self.mux);
            }
            ndk_sys::AMediaMuxer_delete(self.mux);
            ndk_sys::AMediaCodec_stop(self.codec);
            ndk_sys::AMediaCodec_delete(self.codec);
        }
    }
    /// ends the stream and closes the file, which then goes to Downloads/TileSmith and the share sheet (cancelled or
    /// failed: deleted)
    fn finish(mut self, j: &Job, fail: Option<String>) -> Result<PathBuf, String> {
        use ndk_sys::*;
        let cancel = j.cancel.load(Ordering::SeqCst);
        let mut fail = fail;
        if fail.is_none() && !cancel {
            *j.msg.lock().unwrap() = "Finishing the encode…".into();
            let idx = unsafe { AMediaCodec_dequeueInputBuffer(self.codec, 1_000_000) };
            if idx >= 0 {
                unsafe { AMediaCodec_queueInputBuffer(self.codec, idx as usize, 0, 0, (self.n * 1_000_000 / 60) as u64, AMEDIACODEC_BUFFER_FLAG_END_OF_STREAM as u32) };
                if let Err(e) = self.drain(true) {
                    fail = Some(e);
                }
            }
        }
        self.close();
        if cancel || fail.is_some() {
            let _ = std::fs::remove_file(&self.out);
            return match fail {
                Some(f) => Err(f),
                None => Ok(self.out.clone()),
            };
        }
        let name = self.out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let b = std::fs::read(&self.out).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&self.out);
        crate::android::publish(&name, "video/mp4", &b, true)?;
        crate::files::log(&format!("video export: saved {name} to Downloads/TileSmith"));
        Ok(PathBuf::from("Downloads/TileSmith").join(name))
    }
}
