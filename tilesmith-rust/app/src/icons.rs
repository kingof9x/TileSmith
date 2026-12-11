//! Small pictures for the panel: the signal-flow choices (wpatSvg in today's app): 3 x 3 tiles, the first line lit
//! with a white arrow showing where the cable starts and which way it runs, the rest of the path in grey.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use tilesmith_core::wiring::block_path;
use tilesmith_render::tiny_skia::{
    Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

fn paint(hex: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
        255,
    ));
    p.anti_alias = true;
    p
}

pub fn flow_icon(corner: &str, dir: &str, snake: bool) -> Image {
    const N: i64 = 3;
    let (cs, g, o) = (11.0f32, 1.5f32, 3.0f32);
    let w = 2.0 * o + N as f32 * cs + (N - 1) as f32 * g;
    let k = 2.0f32;
    let mut pm = Pixmap::new((w * k) as u32, (w * k) as u32).unwrap();
    let t = Transform::from_scale(k, k);
    let v = dir == "Vertical";
    let rt = corner.to_lowercase().contains("right");
    let bt = corner.to_lowercase().starts_with("bottom");
    let xy = |(a, b): (i64, i64)| {
        let (mut c, mut r) = if v { (b, a) } else { (a, b) };
        if rt {
            c = N - 1 - c;
        }
        if bt {
            r = N - 1 - r;
        }
        (c, r)
    };
    let path: Vec<(i64, i64)> = block_path(N, N, snake).into_iter().map(xy).collect();
    let cen = |(c, r): (i64, i64)| {
        (
            o + c as f32 * (cs + g) + cs / 2.0,
            o + r as f32 * (cs + g) + cs / 2.0,
        )
    };
    let first: Vec<(i64, i64)> = path[..N as usize].to_vec();
    let mut pb = PathBuilder::new();
    pb.push_rect(Rect::from_xywh(0.0, 0.0, w, w).unwrap());
    pm.fill_path(
        &pb.finish().unwrap(),
        &paint(0x111111),
        FillRule::Winding,
        t,
        None,
    );
    for r in 0..N {
        for c in 0..N {
            let rect =
                Rect::from_xywh(o + c as f32 * (cs + g), o + r as f32 * (cs + g), cs, cs).unwrap();
            pm.fill_rect(
                rect,
                &paint(if first.contains(&(c, r)) {
                    0x2a9fd0
                } else {
                    0x17607c
                }),
                t,
                None,
            );
        }
    }
    let pts: Vec<(f32, f32)> = path.iter().map(|&q| cen(q)).collect();
    let (a, e) = (pts[0], pts[N as usize - 1]);
    let (dx, dy) = ((e.0 - a.0).signum(), (e.1 - a.1).signum());
    let (dx, dy) = (
        if e.0 == a.0 { 0.0 } else { dx },
        if e.1 == a.1 { 0.0 } else { dy },
    );
    let s0 = (a.0 - dx * 2.0, a.1 - dy * 2.0);
    let e0 = (e.0 + dx * 4.5, e.1 + dy * 4.5);
    let h = 4.6;
    // grey rest of the path
    let mut pb = PathBuilder::new();
    for (i, q) in pts[N as usize - 1..].iter().enumerate() {
        if i == 0 {
            pb.move_to(q.0, q.1)
        } else {
            pb.line_to(q.0, q.1)
        }
    }
    if let Some(p) = pb.finish() {
        pm.stroke_path(
            &p,
            &paint(0xb9b9b9),
            &Stroke {
                width: 2.2,
                ..Default::default()
            },
            t,
            None,
        );
    }
    // white arrow along the first line
    let mut pb = PathBuilder::new();
    pb.move_to(s0.0, s0.1);
    pb.line_to(e0.0 - dx * 2.0, e0.1 - dy * 2.0);
    if let Some(p) = pb.finish() {
        pm.stroke_path(
            &p,
            &paint(0xffffff),
            &Stroke {
                width: 2.4,
                ..Default::default()
            },
            t,
            None,
        );
    }
    let mut pb = PathBuilder::new();
    pb.move_to(e0.0, e0.1);
    pb.line_to(e0.0 - dx * h - dy * h, e0.1 - dy * h - dx * h);
    pb.line_to(e0.0 - dx * h + dy * h, e0.1 - dy * h + dx * h);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint(0xffffff), FillRule::Winding, t, None);
    }
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height());
    Image::from_rgba8_premultiplied(buf)
}
