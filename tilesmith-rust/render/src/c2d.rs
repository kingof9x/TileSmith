//! A small canvas-2D-style drawing context over a tiny-skia picture (save/restore, translate/scale/rotate, paths with
//! rounded rectangles, ellipses and arcs, fill, stroke, clip, text), so drawing code from index.html can be ported line
//! by line (the technicians, the carried tile, the motor rig).
use crate::text::{self, Align, Face};
use std::rc::Rc;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke,
    StrokeDash, Transform,
};

#[derive(Clone)]
struct St {
    t: Transform,
    fill: Color,
    stroke: Color,
    lw: f32,
    round: bool,
    cap: bool,
    dash: Vec<f32>,
    dash_off: f32,
    clip: Option<Rc<Clip>>,
}

pub struct C2<'a> {
    pub pm: &'a mut Pixmap,
    st: St,
    stack: Vec<St>,
    pb: PathBuilder,
}

/// a colour from "#rgb", "#rrggbb" or "rgba(r,g,b,a)" / "rgb(r,g,b)"
pub fn col(s: &str) -> Color {
    if let Some(r) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")) {
        let v: Vec<f32> = r
            .trim_end_matches(')')
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        let a = v.get(3).copied().unwrap_or(1.0);
        return Color::from_rgba8(
            v.first().copied().unwrap_or(0.0).round() as u8,
            v.get(1).copied().unwrap_or(0.0).round() as u8,
            v.get(2).copied().unwrap_or(0.0).round() as u8,
            (a.clamp(0.0, 1.0) * 255.0).round() as u8,
        );
    }
    crate::rgb(s)
}

/// sh(h, k): the colour h darkened (k < 1) or brightened (k > 1)
pub fn shade(h: &str, k: f64) -> Color {
    let c = crate::rgb(h);
    let f = |v: f32| ((v as f64 * 255.0).round() * k).round().clamp(0.0, 255.0) as u8;
    Color::from_rgba8(f(c.red()), f(c.green()), f(c.blue()), 255)
}

impl<'a> C2<'a> {
    pub fn new(pm: &'a mut Pixmap) -> C2<'a> {
        C2 {
            pm,
            st: St {
                t: Transform::identity(),
                fill: Color::BLACK,
                stroke: Color::BLACK,
                lw: 1.0,
                round: false,
                cap: false,
                dash: vec![],
                dash_off: 0.0,
                clip: None,
            },
            stack: vec![],
            pb: PathBuilder::new(),
        }
    }
    pub fn save(&mut self) {
        self.stack.push(self.st.clone());
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.st = s;
        }
    }
    pub fn translate(&mut self, x: f64, y: f64) {
        self.st.t = self.st.t.pre_translate(x as f32, y as f32);
    }
    pub fn scale(&mut self, x: f64, y: f64) {
        self.st.t = self.st.t.pre_scale(x as f32, y as f32);
    }
    /// radians, clockwise on screen like the canvas
    pub fn rotate(&mut self, a: f64) {
        self.st.t = self
            .st
            .t
            .pre_concat(Transform::from_rotate(a.to_degrees() as f32));
    }
    pub fn fill_style(&mut self, c: Color) {
        self.st.fill = c;
    }
    pub fn fill_hex(&mut self, s: &str) {
        self.st.fill = col(s);
    }
    pub fn stroke_style(&mut self, c: Color) {
        self.st.stroke = c;
    }
    pub fn line_width(&mut self, w: f64) {
        self.st.lw = w as f32;
    }
    pub fn round_joins(&mut self, on: bool) {
        self.st.round = on;
    }
    pub fn line_dash(&mut self, d: &[f64], off: f64) {
        self.st.dash = d.iter().map(|&x| x as f32).collect();
        self.st.dash_off = off as f32;
    }

    pub fn begin(&mut self) {
        self.pb = PathBuilder::new();
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.pb.move_to(x as f32, y as f32);
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        self.pb.line_to(x as f32, y as f32);
    }
    /// lineCap = 'round' (true) or 'butt'
    pub fn round_caps(&mut self, on: bool) {
        self.st.cap = on;
    }
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        self.pb.quad_to(cx as f32, cy as f32, x as f32, y as f32);
    }
    pub fn close(&mut self) {
        self.pb.close();
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            self.pb.push_rect(r);
        }
    }
    /// beginPath + roundRect
    pub fn rr(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        self.begin();
        let (x, w) = if w < 0.0 { (x + w, -w) } else { (x, w) };
        let (y, h) = if h < 0.0 { (y + h, -h) } else { (y, h) };
        crate::overlay::round_rect(&mut self.pb, x, y, w, h, r);
    }
    /// ellipse(cx, cy, rx, ry, rotation, a0, a1) as a polyline, joined to the path like the canvas does
    pub fn ellipse_arc(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, a0: f64, a1: f64) {
        let n = (((a1 - a0).abs() / std::f64::consts::TAU) * 48.0)
            .ceil()
            .max(6.0) as usize;
        let (sr, cr) = rot.sin_cos();
        for k in 0..=n {
            let a = a0 + (a1 - a0) * k as f64 / n as f64;
            let (ex, ey) = (rx * a.cos(), ry * a.sin());
            let (x, y) = (cx + ex * cr - ey * sr, cy + ex * sr + ey * cr);
            if k == 0 && self.pb.is_empty() {
                self.pb.move_to(x as f32, y as f32);
            } else {
                self.pb.line_to(x as f32, y as f32);
            }
        }
    }
    /// a whole ellipse as its own closed shape
    pub fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64) {
        let (rx, ry) = (rx.abs(), ry.abs());
        if rot == 0.0 {
            if let Some(r) = Rect::from_xywh(
                (cx - rx) as f32,
                (cy - ry) as f32,
                (2.0 * rx) as f32,
                (2.0 * ry) as f32,
            ) {
                self.pb.push_oval(r);
            }
            return;
        }
        let mut q = PathBuilder::new();
        std::mem::swap(&mut q, &mut self.pb);
        self.ellipse_arc(cx, cy, rx, ry, rot, 0.0, std::f64::consts::TAU);
        self.pb.close();
        let e = std::mem::replace(&mut self.pb, q);
        if let Some(p) = e.finish() {
            self.pb.push_path(&p);
        }
    }
    pub fn circle(&mut self, x: f64, y: f64, r: f64) {
        if r > 0.0 {
            self.pb.push_circle(x as f32, y as f32, r as f32);
        }
    }
    /// arc(cx, cy, r, a0, a1) clockwise, joined to the path
    pub fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
        self.ellipse_arc(cx, cy, r, r, 0.0, a0, a1);
    }

    fn path(&self) -> Option<Path> {
        self.pb.clone().finish()
    }
    pub fn fill(&mut self) {
        let Some(p) = self.path() else { return };
        if self.st.fill.alpha() == 0.0 {
            return;
        }
        let mut pt = Paint::default();
        pt.set_color(self.st.fill);
        pt.anti_alias = true;
        self.pm.fill_path(
            &p,
            &pt,
            FillRule::Winding,
            self.st.t,
            self.st.clip.as_deref().map(|c| &c.0),
        );
    }
    pub fn stroke(&mut self) {
        let Some(p) = self.path() else { return };
        if self.st.stroke.alpha() == 0.0 || self.st.lw <= 0.0 {
            return;
        }
        let mut pt = Paint::default();
        pt.set_color(self.st.stroke);
        pt.anti_alias = true;
        let mut st = Stroke {
            width: self.st.lw,
            ..Default::default()
        };
        if self.st.round {
            st.line_join = LineJoin::Round;
        }
        st.line_cap = if self.st.cap {
            LineCap::Round
        } else {
            LineCap::Butt
        };
        if !self.st.dash.is_empty() {
            let per: f32 = self.st.dash.iter().sum::<f32>()
                * if self.st.dash.len() % 2 == 1 {
                    2.0
                } else {
                    1.0
                };
            let mut d = self.st.dash.clone();
            if d.len() % 2 == 1 {
                d.extend(self.st.dash.clone());
            }
            st.dash = StrokeDash::new(d, self.st.dash_off.rem_euclid(per.max(1e-3)));
        }
        self.pm.stroke_path(
            &p,
            &pt,
            &st,
            self.st.t,
            self.st.clip.as_deref().map(|c| &c.0),
        );
    }
    pub fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let keep = std::mem::take(&mut self.pb);
        self.rect(x, y, w, h);
        self.fill();
        self.pb = keep;
    }
    pub fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let keep = std::mem::take(&mut self.pb);
        self.rect(x, y, w, h);
        self.stroke();
        self.pb = keep;
    }
    /// clip to the current path (intersected with any clip already set)
    pub fn clip(&mut self) {
        let Some(p) = self.path() else { return };
        // a rectangle holding the whole picture clips nothing: no mask (the crew clip to their wall, which is often
        // the whole picture)
        let t = self.st.t;
        if t.kx == 0.0 && t.ky == 0.0 && p.points().len() <= 5 {
            let b = p.bounds();
            let pts = p.points();
            let corner = |q: &tiny_skia::Point| {
                (q.x == b.left() || q.x == b.right()) && (q.y == b.top() || q.y == b.bottom())
            };
            if pts.len() >= 4 && pts.iter().all(corner) {
                let (x0, x1) = (
                    (b.left() * t.sx + t.tx).min(b.right() * t.sx + t.tx),
                    (b.left() * t.sx + t.tx).max(b.right() * t.sx + t.tx),
                );
                let (y0, y1) = (
                    (b.top() * t.sy + t.ty).min(b.bottom() * t.sy + t.ty),
                    (b.top() * t.sy + t.ty).max(b.bottom() * t.sy + t.ty),
                );
                if x0 <= 0.0
                    && y0 <= 0.0
                    && x1 >= self.pm.width() as f32
                    && y1 >= self.pm.height() as f32
                {
                    return;
                }
            }
        }
        let Some(mut m) = Clip::get(self.pm.width(), self.pm.height()) else {
            return;
        };
        m.fill_path(&p, FillRule::Winding, true, self.st.t);
        if let Some(old) = &self.st.clip {
            for (a, b) in m.data_mut().iter_mut().zip(old.0.data()) {
                *a = ((*a as u32 * *b as u32 + 127) / 255) as u8;
            }
        }
        self.st.clip = Some(Rc::new(Clip(m)));
    }
    /// fillText with textBaseline 'middle', centred, in bold sans-serif at px (in current units); the text stays
    /// upright (the transform's scale and place are used, not its rotation or mirroring)
    pub fn text_mid(&mut self, t: &str, x: f64, y: f64, px: f64, max_w: Option<f64>) {
        let tr = self.st.t;
        let mut p = tiny_skia::Point::from_xy(x as f32, y as f32);
        tr.map_point(&mut p);
        let sy = ((tr.kx * tr.kx + tr.sy * tr.sy) as f64).sqrt();
        let sx = ((tr.sx * tr.sx + tr.ky * tr.ky) as f64).sqrt();
        text::draw_max(
            self.pm,
            Face::Bold,
            t,
            p.x as f64,
            p.y as f64,
            px * sy,
            self.st.fill,
            Align::Center,
            None,
            max_w.map(|m| m * sx),
        );
    }
    /// drawImage(im, x, y, w, h) with globalAlpha a, smoothed or not (imageSmoothingEnabled)
    #[allow(clippy::too_many_arguments)]
    pub fn image_alpha(
        &mut self,
        im: &Pixmap,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        a: f64,
        smooth: bool,
    ) {
        if im.width() == 0 || im.height() == 0 || a <= 0.0 {
            return;
        }
        let t = self.st.t.pre_translate(x as f32, y as f32).pre_scale(
            (w / im.width() as f64) as f32,
            (h / im.height() as f64) as f32,
        );
        let q = if smooth {
            tiny_skia::FilterQuality::Bilinear
        } else {
            tiny_skia::FilterQuality::Nearest
        };
        self.pm.draw_pixmap(
            0,
            0,
            im.as_ref(),
            &tiny_skia::PixmapPaint {
                opacity: a.min(1.0) as f32,
                quality: q,
                ..Default::default()
            },
            t,
            self.st.clip.as_deref().map(|c| &c.0),
        );
    }
    /// drawImage(im, x, y, w, h) in current units (no rotation)
    pub fn image(&mut self, im: &Pixmap, x: f64, y: f64, w: f64, h: f64) {
        if im.width() == 0 || im.height() == 0 {
            return;
        }
        let t = self.st.t.pre_translate(x as f32, y as f32).pre_scale(
            (w / im.width() as f64) as f32,
            (h / im.height() as f64) as f32,
        );
        self.pm.draw_pixmap(
            0,
            0,
            im.as_ref(),
            &tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            },
            t,
            self.st.clip.as_deref().map(|c| &c.0),
        );
    }
}

/// a clip mask, given back to this thread's spare masks when done with: the crew is clipped several times a frame,
/// and a new picture-sized mask each time made the memory use climb
pub struct Clip(Mask);

thread_local! {
    static SPARE: std::cell::RefCell<Vec<Mask>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Clip {
    /// a cleared mask of this size
    fn get(w: u32, h: u32) -> Option<Mask> {
        let m = SPARE.with(|s| {
            let mut s = s.borrow_mut();
            let k = s.iter().position(|m| m.width() == w && m.height() == h)?;
            Some(s.swap_remove(k))
        });
        match m {
            Some(mut m) => {
                m.data_mut().fill(0);
                Some(m)
            }
            None => Mask::new(w, h),
        }
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        let m = std::mem::replace(&mut self.0, Mask::new(1, 1).expect("1 x 1"));
        SPARE.with(|s| {
            let mut s = s.borrow_mut();
            s.push(m);
            // a few in use at once (walls of different sizes, nested clips): keep up to 64 MB of them
            while s.len() > 1 && s.iter().map(|m| m.data().len()).sum::<usize>() > 64 << 20 {
                s.remove(0);
            }
        });
    }
}
