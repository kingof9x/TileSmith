//! Video export (Animation Options › Video export): frames are drawn one by one at 1/60 s steps (not in real time)
//! and piped as raw RGBA into ffmpeg, which writes the video into Videos/TileSmith (Movies/TileSmith on a Mac), so
//! nothing is dropped or doubled. ffmpeg comes from TileSmith's add-ons folder, next to the app, or the system
//! (TILESMITH_FFMPEG overrides), and must have the encoder of the chosen format.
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

/// what to export: the DVD logo loop of these canvases
pub struct Req {
    pub cvs: Vec<(usize, Canvas)>,
    pub s: Map<String, Value>,
    pub fmt: String,
    pub hap: String,
    pub ff: PathBuf,
    /// the clock the still patterns are held at
    pub t0: f64,
}

/// starts the DVD logo loop export in the background
pub fn start_dvd(r: Req) {
    let j = Arc::new(Job::default());
    *job().lock().unwrap() = Some(j.clone());
    std::thread::spawn(move || {
        let mut last = None;
        let many = r.cvs.len() > 1;
        for (cc, c) in &r.cvs {
            if j.cancel.load(Ordering::SeqCst) {
                break;
            }
            match dvd_loop(&j, &r, *cc, c, many) {
                Ok(p) => last = Some(p),
                Err(e) => {
                    *j.msg.lock().unwrap() = e;
                    j.done.store(true, Ordering::SeqCst);
                    return;
                }
            }
        }
        if j.cancel.load(Ordering::SeqCst) {
            *j.msg.lock().unwrap() = "Loop export cancelled.".into();
        } else if let Some(p) = last {
            *j.msg.lock().unwrap() = format!("Saved a {} s perfect loop: {}", loop_len(&r.s), p.display());
            *j.out.lock().unwrap() = Some(p);
        }
        j.done.store(true, Ordering::SeqCst);
    });
}

fn loop_len(s: &Map<String, Value>) -> u32 {
    s.get("dvdLoopLen").and_then(|v| v.as_f64()).unwrap_or(30.0).round().max(4.0) as u32
}

fn out_path(kind: &str, extra: &str, ext: &str, tag: &str) -> Result<PathBuf, String> {
    let d = home().join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join("TileSmith");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let n = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let tag: String = tag.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    Ok(d.join(format!("tilesmith-{kind}{extra}-{n}{tag}.{ext}")))
}

fn dvd_loop(j: &Job, r: &Req, cc: usize, c: &Canvas, many: bool) -> Result<PathBuf, String> {
    let tl = loop_len(&r.s);
    let n = tl * 60;
    let (_, _, ext, _) = format(&r.fmt);
    let out = out_path("dvd-loop", &format!("-{tl}s"), ext, &if many { format!("-{}", c.name) } else { String::new() })?;
    let (w, h) = (c.cw.max(1), c.ch.max(1));
    let mut cmd = Command::new(&r.ff);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-framerate", "60", "-i", "pipe:0"])
        .args(args(&r.fmt, &r.hap))
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut pr = hide(&mut cmd).spawn().map_err(|e| format!("ffmpeg did not start: {e}"))?;
    let mut stdin = pr.stdin.take().unwrap();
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
    crate::files::log(&format!("video export: DVD loop {tl} s, {w}x{h}, {} to {}", r.fmt, out.display()));
    let name = if many { format!(" ({})", c.name) } else { String::new() };
    let mut fail = None;
    let mut anim: Option<tilesmith_render::Anim> = None;
    for i in 0..n {
        if j.cancel.load(Ordering::SeqCst) {
            break;
        }
        tilesmith_render::dvd::set_loop_time(Some(i as f64 / 60.0));
        let px = match anim.as_mut() {
            Some(a) => {
                a.step(c, &r.s, r.t0);
                a.frame.data().to_vec()
            }
            None => match tilesmith_render::Anim::new(c, &r.s, cc, r.t0) {
                Some(a) => {
                    let d = a.frame.data().to_vec();
                    anim = Some(a);
                    d
                }
                None => tilesmith_render::render_at(c, &r.s, cc, r.t0).data().to_vec(),
            },
        };
        if let Err(e) = stdin.write_all(&px) {
            fail = Some(format!("ffmpeg stopped: {e}"));
            break;
        }
        if i % 6 == 0 {
            *j.msg.lock().unwrap() = format!("Exporting perfect loop{name}: {}% ({i} of {n} frames). Click again to cancel.", i * 100 / n);
        }
    }
    tilesmith_render::dvd::set_loop_time(None);
    drop(stdin);
    if j.cancel.load(Ordering::SeqCst) || fail.is_some() {
        let _ = pr.kill();
        let _ = pr.wait();
        let _ = std::fs::remove_file(&out);
        return match fail {
            Some(f) => Err(format!("{f} {}", tail(&err.lock().unwrap()))),
            None => Ok(out),
        };
    }
    *j.msg.lock().unwrap() = "Finishing the encode…".into();
    let st = pr.wait().map_err(|e| e.to_string())?;
    // the reader thread finishes once ffmpeg has closed its messages
    std::thread::sleep(std::time::Duration::from_millis(50));
    if !st.success() {
        return Err(format!("Encoding failed: {}", tail(&err.lock().unwrap())));
    }
    crate::files::log(&format!("video export: saved {}", out.display()));
    Ok(out)
}

fn tail(s: &str) -> String {
    let t = s.trim();
    t.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect()
}

/// opens the folder with the saved video, the file selected where the system can
pub fn show_in_folder(p: &std::path::Path) {
    #[cfg(windows)]
    let _ = hide(&mut Command::new("explorer")).arg(format!("/select,{}", p.display())).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-R").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(p.parent().unwrap_or(p)).spawn();
}
