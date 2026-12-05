//! The Cabinet IDs test pattern (cidPat in index.html): flat tiles tinted by port, the ID in each, the cable drawn
//! from tile to tile and a dot where each port starts.
use crate::text::{self, Align, Face};
use crate::{fill_rect, rgb, Ctx};
use serde_json::{Map, Value};
use std::collections::HashMap;
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::tables;
use tilesmith_core::wiring::Cab;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

/// per port: [fill on the wall, edge, fill on paper] (CIDCOL)
pub fn cid_col(p: usize) -> [Color; 3] {
    let t = tables().get("CIDCOL");
    let n = t.as_array().map(|a| a.len()).unwrap_or(1).max(1);
    let row = &t[(p.max(1) - 1) % n];
    let c = |i: usize| rgb(row[i].as_str().unwrap_or("#000"));
    [c(0), c(1), c(2)]
}

fn stroke(c: &mut Pixmap, pb: PathBuilder, width: f64, col: Color, dash: Option<(f64, f64)>) {
    let Some(path) = pb.finish() else { return };
    let mut p = Paint::default();
    p.set_color(col);
    p.anti_alias = true;
    let mut st = Stroke {
        width: width as f32,
        ..Default::default()
    };
    if let Some((a, b)) = dash {
        st.dash = StrokeDash::new(vec![a as f32, b as f32], 0.0);
    }
    c.stroke_path(&path, &p, &st, Transform::identity(), None);
}

pub fn cid_pat(c: &mut Pixmap, ctx: &Ctx, m: &Map<String, Value>, w: f64, h: f64) {
    let pc = pieces(&W::of(m));
    let id = Transform::identity();
    fill_rect(c, 0.0, 0.0, w, h, rgb("#07090c"), id);
    let ids: &[Cab] = ctx.cids;
    let by: HashMap<_, _> = ids.iter().map(|x| (x.e, x)).collect();
    for q in &pc.list {
        let x = by.get(&(q.u, q.v)).copied();
        let (qx, qy, qw, qh) = (q.x as f64, q.y as f64, q.w as f64, q.h as f64);
        let (fill, edge) = match x {
            Some(x) => {
                let k = cid_col(x.p);
                (k[0], k[1])
            }
            None => (rgb("#161b22"), rgb("#3a4450")),
        };
        let b = 1f64.max(qw.min(qh) * 0.025);
        fill_rect(c, qx, qy, qw, qh, fill, id);
        if let Some(r) = Rect::from_xywh(
            (qx + b / 2.0) as f32,
            (qy + b / 2.0) as f32,
            (qw - b) as f32,
            (qh - b) as f32,
        ) {
            let mut pb = PathBuilder::new();
            pb.push_rect(r);
            stroke(c, pb, b, edge, None);
        }
        let t = x.map(|x| x.id.as_str()).unwrap_or("–");
        let mut fs = 5f64.max(qh * 0.28);
        let tw = text::width_in(Face::Bold, t, fs);
        if tw > qw * 0.84 {
            fs = 4f64.max(fs * qw * 0.84 / tw);
        }
        let col = if x.is_some() {
            Color::WHITE
        } else {
            rgb("#5b6672")
        };
        text::draw_in(
            c,
            Face::Bold,
            t,
            qx + qw / 2.0,
            qy + qh * 0.44,
            fs,
            col,
            Align::Center,
            None,
        );
        if let Some(x) = x {
            let s = format!("C{} R{}{}", x.col, x.row, if x.half { " ½" } else { "" });
            text::draw_in(
                c,
                Face::Sans,
                &s,
                qx + qw / 2.0,
                qy + qh * 0.44 + fs * 0.82,
                fs * 0.45,
                edge,
                Align::Center,
                None,
            );
        }
    }
    // the data paths overlay already draws the cables and port badges
    if ctx
        .s
        .get("showData")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return;
    }
    let mut ports: Vec<Vec<&Cab>> = vec![];
    for x in ids {
        match ports.last_mut() {
            Some(a) if a[0].p == x.p => a.push(x),
            _ => ports.push(vec![x]),
        }
    }
    for pt in ports {
        let k = cid_col(pt[0].p);
        let Some(q0) = pc.of(pt[0].e) else { continue };
        let mm = (q0.w.min(q0.h)) as f64;
        let xy = |x: &Cab| {
            pc.of(x.e).map(|q| {
                (
                    q.x as f64 + q.w as f64 * 0.94,
                    q.y as f64 + q.h as f64 * 0.84,
                )
            })
        };
        if pt.len() > 1 {
            let mut pb = PathBuilder::new();
            for (i, x) in pt.iter().enumerate() {
                if let Some((px, py)) = xy(x) {
                    if i == 0 {
                        pb.move_to(px as f32, py as f32);
                    } else {
                        pb.line_to(px as f32, py as f32);
                    }
                }
            }
            let mut e = k[1];
            e.apply_opacity(0.75);
            stroke(c, pb, 1f64.max(mm * 0.02), e, Some((mm * 0.06, mm * 0.04)));
        }
        let r = 3f64.max(mm * 0.1);
        let (cx, cy) = (q0.x as f64 + r * 1.3, q0.y as f64 + r * 1.3);
        let mut pb = PathBuilder::new();
        pb.push_circle(cx as f32, cy as f32, r as f32);
        if let Some(path) = pb.finish() {
            let mut p = Paint::default();
            p.set_color(k[1]);
            p.anti_alias = true;
            c.fill_path(&path, &p, tiny_skia::FillRule::Winding, id, None);
        }
        text::draw_in(
            c,
            Face::Bold,
            &format!("P{}", pt[0].p),
            cx,
            cy,
            r * 0.95,
            Color::BLACK,
            Align::Center,
            None,
        );
    }
}
