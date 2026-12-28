//! The Signal path diagram of the Engineering data (sigSVG in today's app): the main processor, each wall's P# lines
//! (over a fibre trunk and breakout box on fibre walls), and where its R# backup lines go.
use crate::text::{draw_in, Align, Face};
use tilesmith_core::info::red_plan;
use tilesmith_core::wiring::{port_plan, proc_on};
use tilesmith_core::Project;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

/// pixels per diagram unit
const K: f32 = 2.0;

fn col(h: u32, a: f32) -> Color {
    Color::from_rgba8(
        (h >> 16) as u8,
        (h >> 8) as u8,
        h as u8,
        (a * 255.0).round() as u8,
    )
}

struct D {
    pm: Pixmap,
    /// text in the theme's colour goes on its own layer (white), tinted by the window
    tm: Pixmap,
}

impl D {
    fn stroke(&mut self, pb: PathBuilder, c: Color, w: f32, dash: Option<(f32, f32)>) {
        let Some(p) = pb.finish() else { return };
        let mut pt = Paint::default();
        pt.set_color(c);
        pt.anti_alias = true;
        let st = Stroke {
            width: w,
            dash: dash.and_then(|(a, b)| StrokeDash::new(vec![a, b], 0.0)),
            ..Default::default()
        };
        self.pm
            .stroke_path(&p, &pt, &st, Transform::from_scale(K, K), None);
    }
    fn line(
        &mut self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        c: Color,
        w: f32,
        dash: Option<(f32, f32)>,
    ) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        self.stroke(pb, c, w, dash);
    }
    /// M x0 y0 C c1 c2 end
    fn curve(&mut self, p: [f32; 8], c: Color, w: f32, dash: Option<(f32, f32)>) {
        let mut pb = PathBuilder::new();
        pb.move_to(p[0], p[1]);
        pb.cubic_to(p[2], p[3], p[4], p[5], p[6], p[7]);
        self.stroke(pb, c, w, dash);
    }
    /// c None: the theme's text colour
    fn text(&mut self, t: &str, x: f32, y: f32, px: f32, c: Option<Color>, center: bool) {
        // SVG text sits on its baseline; draw_in places the middle of lower-case letters on y
        let px2 = (px * K) as f64;
        let mid = (y * K) as f64 - px2 * 0.27578;
        let al = if center { Align::Center } else { Align::Left };
        match c {
            Some(c) => draw_in(
                &mut self.pm,
                Face::Sans,
                t,
                (x * K) as f64,
                mid,
                px2,
                c,
                al,
                None,
            ),
            None => draw_in(
                &mut self.tm,
                Face::Sans,
                t,
                (x * K) as f64,
                mid,
                px2,
                Color::WHITE,
                al,
                None,
            ),
        }
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color, fill: Option<Color>, dash: bool) {
        let Some(r) = Rect::from_xywh(x, y, w, h) else {
            return;
        };
        if let Some(f) = fill {
            let mut pt = Paint::default();
            pt.set_color(f);
            self.pm.fill_rect(r, &pt, Transform::from_scale(K, K), None);
        }
        let mut pb = PathBuilder::new();
        pb.push_rect(r);
        self.stroke(pb, c, 1.0, if dash { Some((3.0, 2.0)) } else { None });
    }
    fn bx(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, c: Color, dash: bool) {
        // rx 3: a rounded box
        let mut pb = PathBuilder::new();
        let r = 3.0;
        pb.move_to(x + r, y);
        pb.line_to(x + w - r, y);
        pb.quad_to(x + w, y, x + w, y + r);
        pb.line_to(x + w, y + h - r);
        pb.quad_to(x + w, y + h, x + w - r, y + h);
        pb.line_to(x + r, y + h);
        pb.quad_to(x, y + h, x, y + h - r);
        pb.line_to(x, y + r);
        pb.quad_to(x, y, x + r, y);
        pb.close();
        self.stroke(pb, c, 1.4, if dash { Some((3.0, 2.0)) } else { None });
        self.text(t, x + w / 2.0, y + h / 2.0 + 3.5, 12.8, None, true);
    }
}

/// the diagram as two images (2 pixels per unit, 340 units wide): the lines and coloured labels, and the text to show
/// in the theme's text colour (white, for tinting). None when no port is wired.
pub fn sig_image(p: &Project) -> Option<(Pixmap, Pixmap)> {
    let s = &p.s;
    let walls = &p.canvas().walls;
    let n = walls.len();
    if n == 0 || !proc_on(s) {
        return None;
    }
    let plan = port_plan(s, walls);
    let rp = red_plan(s, walls, &plan);
    if rp.p == 0 {
        return None;
    }
    let dy = 80.0;
    let h = (24.0 + n as f32 * dy + if rp.back > 0 { 50.0 } else { 0.0 }).max(120.0);
    let (a, bk, fi, red) = (
        col(0x0b8aa6, 1.0),
        col(0xc47a00, 1.0),
        col(0xc026d3, 1.0),
        col(0xd4322c, 1.0),
    );
    let (my, by) = (14.0, h - 44.0);
    let (iw, ih) = ((340.0 * K) as u32, (h * K).ceil() as u32);
    let mut d = D {
        pm: Pixmap::new(iw, ih)?,
        tm: Pixmap::new(iw, ih)?,
    };
    for (i, w) in walls.iter().enumerate() {
        let y = 12.0 + i as f32 * dy;
        let g = rp.got[i].as_str();
        let f = rp.fib.get(i).copied().unwrap_or(false);
        let has = plan.get(i).is_some_and(|x| !x.is_empty());
        let name = w
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or(format!("Wall {}", i + 1));
        d.text(&name, 232.0, y + 5.0, 13.5, None, false);
        d.rect(
            232.0,
            y + 10.0,
            96.0,
            22.0,
            a,
            Some(col(0x0b8aa6, 0.15)),
            false,
        );
        d.text(
            if has { "P# in" } else { "not wired" },
            236.0,
            y + 24.0,
            11.5,
            Some(a),
            false,
        );
        if !has {
            continue;
        }
        if f {
            d.curve(
                [
                    78.0,
                    my + 12.0,
                    120.0,
                    my + 12.0,
                    120.0,
                    y + 20.0,
                    150.0,
                    y + 20.0,
                ],
                a,
                1.6,
                None,
            );
            d.line(150.0, y + 20.0, 200.0, y + 20.0, fi, 2.0, Some((5.0, 3.0)));
            d.bx(200.0, y + 13.0, 24.0, 14.0, "box", fi, false);
            d.line(224.0, y + 20.0, 232.0, y + 20.0, a, 1.6, None);
        } else {
            d.curve(
                [
                    78.0,
                    my + 12.0,
                    150.0,
                    my + 12.0,
                    160.0,
                    y + 20.0,
                    232.0,
                    y + 20.0,
                ],
                a,
                1.6,
                None,
            );
        }
        match g {
            "Loop" => {
                d.curve(
                    [
                        328.0,
                        y + 30.0,
                        340.0,
                        y + 48.0,
                        200.0,
                        y + 46.0,
                        78.0,
                        my + 20.0,
                    ],
                    bk,
                    1.5,
                    Some((5.0, 3.0)),
                );
                d.text("R# loop", 232.0, y + 46.0, 11.5, Some(bk), false);
            }
            "Full" | "Backup processor" => {
                if g == "Full" && f {
                    d.curve(
                        [
                            328.0,
                            y + 30.0,
                            336.0,
                            y + 40.0,
                            236.0,
                            y + 38.0,
                            224.0,
                            y + 38.0,
                        ],
                        bk,
                        1.5,
                        None,
                    );
                    d.bx(200.0, y + 31.0, 24.0, 14.0, "box", fi, false);
                    d.line(200.0, y + 38.0, 150.0, y + 38.0, fi, 2.0, Some((5.0, 3.0)));
                    d.curve(
                        [
                            150.0,
                            y + 38.0,
                            110.0,
                            y + 38.0,
                            110.0,
                            by + 12.0,
                            78.0,
                            by + 12.0,
                        ],
                        bk,
                        1.5,
                        Some((5.0, 3.0)),
                    );
                } else {
                    d.curve(
                        [
                            328.0,
                            y + 30.0,
                            340.0,
                            y + 52.0,
                            200.0,
                            y + 50.0,
                            78.0,
                            by + 12.0,
                        ],
                        bk,
                        1.5,
                        Some(if g == "Full" { (2.0, 2.0) } else { (5.0, 3.0) }),
                    );
                }
                d.text(
                    if g == "Full" {
                        "R# own route"
                    } else {
                        "R# backup"
                    },
                    232.0,
                    y + 46.0,
                    11.5,
                    Some(bk),
                    false,
                );
            }
            _ => d.text(
                if g == "Spare processor" {
                    "spare on truck"
                } else {
                    "no backup"
                },
                232.0,
                y + 46.0,
                11.5,
                Some(if g == "None" { red } else { bk }),
                false,
            ),
        }
        let want = w.get("wred").and_then(|v| v.as_str()).unwrap_or("");
        if g != want {
            let t = match want {
                "Full" => "Full",
                "Backup processor" => "Backup",
                "Loop" => "Loop",
                "Spare processor" => "Spare",
                _ => "None",
            };
            d.text(
                &format!("wanted {t}"),
                232.0,
                y + 60.0,
                10.8,
                Some(red),
                false,
            );
        }
    }
    d.bx(4.0, my, 74.0, 24.0, &format!("Main ×{}", rp.main), a, false);
    if rp.back > 0 {
        d.bx(
            4.0,
            by,
            74.0,
            24.0,
            &format!("Backup ×{}", rp.back),
            bk,
            false,
        );
        if s.get("rlink").and_then(|v| v.as_bool()).unwrap_or(false) {
            d.line(
                41.0,
                my + 24.0,
                41.0,
                by,
                col(0x888888, 1.0),
                1.0,
                Some((2.0, 2.0)),
            );
        }
    }
    if rp.spare > 0 {
        d.bx(
            4.0,
            if rp.back > 0 { by - 30.0 } else { by },
            74.0,
            20.0,
            "Spare",
            bk,
            true,
        );
    }
    Some((d.pm, d.tm))
}
