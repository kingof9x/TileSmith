//! Report a bug / feedback: a screenshot of the window, red-pen markup drawn on it, then the marked-up PNG saved to
//! the Downloads folder and an e-mail prepared in the user's mail program. Nothing is sent without the user.
use tilesmith_render::tiny_skia::{Color, IntSize, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub struct Line {
    pub c: [u8; 4],
    pub w: f32,
    pub pts: Vec<(f32, f32)>,
}

#[derive(Default)]
pub struct Bug {
    /// the screenshot
    shot: Option<Pixmap>,
    /// the screenshot with every finished line on it (redrawn after Undo / Clear)
    base: Option<Pixmap>,
    pub lines: Vec<Line>,
    pub drawing: bool,
}

impl Bug {
    /// a new report from the window's picture (RGBA, w x h)
    pub fn new(rgba: Vec<u8>, w: u32, h: u32) -> Option<Bug> {
        let mut px = Pixmap::from_vec(rgba, IntSize::from_wh(w, h)?)?;
        // the window is opaque; make sure of it so the PNG has no see-through parts
        for p in px.data_mut().chunks_exact_mut(4) {
            p[3] = 255;
        }
        Some(Bug { base: Some(px.clone()), shot: Some(px), ..Default::default() })
    }

    pub fn size(&self) -> (u32, u32) {
        self.shot.as_ref().map(|p| (p.width(), p.height())).unwrap_or((1, 1))
    }

    pub fn down(&mut self, x: f32, y: f32, c: [u8; 4], w: f32) {
        self.lines.push(Line { c, w, pts: vec![(x, y)] });
        self.drawing = true;
    }

    pub fn moved(&mut self, x: f32, y: f32) {
        if self.drawing {
            if let Some(l) = self.lines.last_mut() {
                l.pts.push((x, y));
            }
        }
    }

    pub fn up(&mut self) {
        if std::mem::take(&mut self.drawing) {
            if let (Some(b), Some(l)) = (self.base.as_mut(), self.lines.last()) {
                draw(b, l);
            }
        }
    }

    pub fn undo(&mut self) {
        self.drawing = false;
        self.lines.pop();
        self.rebase();
    }

    pub fn clear(&mut self) {
        self.drawing = false;
        self.lines.clear();
        self.rebase();
    }

    fn rebase(&mut self) {
        self.base = self.shot.clone();
        if let Some(b) = self.base.as_mut() {
            for l in &self.lines {
                draw(b, l);
            }
        }
    }

    /// the screenshot with the markup, as the dialog shows it and as the PNG is saved
    pub fn picture(&self) -> Option<Pixmap> {
        let mut p = self.base.clone()?;
        if self.drawing {
            if let Some(l) = self.lines.last() {
                draw(&mut p, l);
            }
        }
        Some(p)
    }

    pub fn image(&self) -> slint::Image {
        match self.picture() {
            Some(p) => {
                let b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(p.data(), p.width(), p.height());
                slint::Image::from_rgba8(b)
            }
            None => slint::Image::default(),
        }
    }
}

fn draw(p: &mut Pixmap, l: &Line) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(l.c[0], l.c[1], l.c[2], l.c[3]));
    paint.anti_alias = true;
    let st = Stroke { width: l.w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    let mut pb = PathBuilder::new();
    let (x0, y0) = l.pts[0];
    pb.move_to(x0, y0);
    if l.pts.len() == 1 {
        // a click without moving leaves a dot
        pb.line_to(x0 + 0.01, y0);
    }
    for &(x, y) in &l.pts[1..] {
        pb.line_to(x, y);
    }
    if let Some(path) = pb.finish() {
        p.stroke_path(&path, &paint, &st, Transform::identity(), None);
    }
}

/// the Downloads folder (or the home folder where there is none)
pub fn downloads() -> std::path::PathBuf {
    let home = std::path::PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default());
    // Linux: the folder named in user-dirs.dirs (it has another name in other languages)
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let cfg = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).unwrap_or(home.join(".config"));
        if let Ok(t) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
            for l in t.lines() {
                if let Some(v) = l.strip_prefix("XDG_DOWNLOAD_DIR=") {
                    let v = v.trim().trim_matches('"').replace("$HOME", &home.to_string_lossy());
                    let d = std::path::PathBuf::from(v);
                    if d.is_dir() {
                        return d;
                    }
                }
            }
        }
    }
    let d = home.join("Downloads");
    if d.is_dir() {
        d
    } else {
        home
    }
}

/// Save screenshot & open email: the PNG goes to the Downloads folder, then the mail program opens with the
/// description. Returns the message for the status line.
pub fn send(b: &Bug, desc: &str) -> String {
    let Some(p) = b.picture() else { return "There is no screenshot to save.".into() };
    // phones: the marked-up screenshot goes to the share sheet with the description, so it can be emailed straight away
    #[cfg(target_os = "android")]
    {
        let name = format!("tilesmith-bugreport-{}.png", crate::info::now_ms() as u64);
        let desc = if desc.trim().is_empty() { "(no description entered)" } else { desc.trim() };
        let subject = format!("TileSmith bug report / feedback (v{})", crate::info::VERSION);
        match p.encode_png() {
            Ok(png) => crate::android::publish_mail(&name, "image/png", &png, true, Some((crate::info::EMAIL, &subject, desc)))
                .unwrap_or_else(|e| format!("Could not save the screenshot ({e}).")),
            Err(e) => format!("Could not save the screenshot ({e})."),
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let ms = crate::info::now_ms() as u64;
        let name = format!("tilesmith-bugreport-{ms}.png");
        let f = downloads().join(&name);
        let saved = p.encode_png().map_err(|e| e.to_string()).and_then(|png| std::fs::write(&f, png).map_err(|e| e.to_string()));
        let desc = desc.trim();
        let body = format!(
            "{}\n\n— A marked-up screenshot was saved as {}. Please attach it to this email before sending. —",
            if desc.is_empty() { "(no description entered)" } else { desc },
            f.display()
        );
        crate::info::open_mail(&format!("TileSmith bug report / feedback (v{})", crate::info::VERSION), &body);
        match saved {
            Ok(()) => format!("Screenshot saved as {}. Attach it to the email before sending.", f.display()),
            Err(e) => format!("Could not save the screenshot ({e}). The email opened without it."),
        }
    }
}
