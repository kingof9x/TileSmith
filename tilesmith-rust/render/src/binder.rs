//! Export binder (exportPDF(true) in today's app): a cover, contents, the canvas, a location map, a page per LED
//! wall, the cabinet IDs, a pull sheet, the spec sheet and the cable labels. Also the cabinet ID sheet on its own.
use crate::pdf::{
    label_pdf_pages, paper, pdf_build, pdf_n, pdf_w, pdf_wrap, raster_page, spec_pages,
    spec_sections, PdfPage,
};
use crate::text::{self, Align, Face};
use crate::{fill_rect, rgb};
use image::{imageops, RgbImage};
use tilesmith_core::catalog::tables;
use tilesmith_core::eng::{pieces, totals, W};
use tilesmith_core::info::{fixed, js, sections, Row, RowKind};
use tilesmith_core::power::pd_on;
use tilesmith_core::pull::{b_sub, pull_items, pull_walls};
use tilesmith_core::sets::{zone_of, zones};
use tilesmith_core::wiring::{cab_ids, proc_on};
use tilesmith_core::Project;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

fn pm_rgb(pm: &Pixmap) -> RgbImage {
    let mut o = RgbImage::new(pm.width(), pm.height());
    for (d, px) in o.pixels_mut().zip(pm.pixels()) {
        let q = px.demultiply();
        *d = image::Rgb([q.red(), q.green(), q.blue()]);
    }
    o
}

fn jpeg(img: &RgbImage, q: u8) -> Vec<u8> {
    let mut b = vec![];
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, q).encode(
        img.as_raw(),
        img.width(),
        img.height(),
        image::ExtendedColorType::Rgb8,
    );
    b
}

/// the picture scaled so its longer side is at most 2400 px (k = min(1, 2400 / longer side))
fn shrink(img: &RgbImage, k: f64) -> RgbImage {
    let (w, h) = (
        ((img.width() as f64 * k).round() as u32).max(1),
        ((img.height() as f64 * k).round() as u32).max(1),
    );
    if (w, h) == (img.width(), img.height()) {
        img.clone()
    } else {
        imageops::resize(img, w, h, imageops::FilterType::Triangle)
    }
}

fn nm(w: &serde_json::Map<String, serde_json::Value>, i: usize) -> String {
    match w.get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("Wall {}", i + 1),
    }
}

fn cv_suffix(p: &Project, ci: usize) -> String {
    if p.cvs.len() > 1 {
        format!(" ({})", p.cvs[ci].name)
    } else {
        String::new()
    }
}

fn place_img(pg: &mut PdfPage, img: &RgbImage, iw: f64, ih: f64, x: f64, top: f64, pw: f64) {
    pg.img = Some((img.width(), img.height(), jpeg(img, 90)));
    pg.o.push(format!(
        "q {} 0 0 {} {} {} cm /Im1 Do Q",
        pdf_n(iw),
        pdf_n(ih),
        pdf_n(x),
        pdf_n(pw - top - ih)
    ));
    pg.rect(x, top, iw, ih, None, Some("#888888"), 0.5);
}

/// the location list with "No location" last (zList)
fn z_list(p: &Project) -> Vec<(i64, String, String)> {
    let z = zones(p);
    if z.is_empty() {
        return vec![];
    }
    let mut o: Vec<(i64, String, String)> = z.into_iter().map(|z| (z.id, z.name, z.c)).collect();
    o.push((0, "No location".into(), "#6b7785".into()));
    o
}

/// zGear(id): the processor and distros staged in location id
fn z_gear(p: &Project, id: i64) -> Vec<String> {
    let zs = zones(p);
    let ok = |v: i64| if zs.iter().any(|z| z.id == v) { v } else { 0 };
    let mut g = vec![];
    if proc_on(&p.s) && ok(p.get_f("zProc") as i64) == id {
        g.push(p.get_s("proc"));
    }
    if pd_on(&p.s) {
        for d in
            p.s.get("dists")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
        {
            if ok(d.get("zone").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64) == id {
                g.push(
                    d.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                );
            }
        }
    }
    g
}

fn hexa(c: &str, a: u8) -> Color {
    let q = rgb(c).to_color_u8();
    Color::from_rgba8(q.red(), q.green(), q.blue(), a)
}

/// zoneMapPages(): the canvas dimmed, each wall outlined in its location's colour with a name tag, and a legend
fn zone_map_pages(p: &Project, pages: &mut Vec<PdfPage>, pw: f64, ph: f64, mg: f64) {
    let zs = zones(p);
    for (ci, c) in p.cvs.iter().enumerate() {
        let mut pg = PdfPage::new(ph, pw);
        let full = crate::render(c, &p.s, ci);
        let k = (1.0f64).min(2400.0 / full.width().max(full.height()) as f64);
        let small = shrink(&pm_rgb(&full), k);
        let mut pm = Pixmap::new(small.width(), small.height()).unwrap();
        for (d, s) in pm.pixels_mut().iter_mut().zip(small.pixels()) {
            *d = tiny_skia::ColorU8::from_rgba(s[0], s[1], s[2], 255).premultiply();
        }
        let (cw, chh) = (pm.width() as f64, pm.height() as f64);
        fill_rect(
            &mut pm,
            0.0,
            0.0,
            cw,
            chh,
            Color::from_rgba8(0, 0, 0, 128),
            Transform::identity(),
        );
        let fs = (12.0f64).max((cw.max(chh) / 55.0).round());
        for (wi, w) in c.walls.iter().enumerate() {
            let zid = zone_of(p, w);
            let z = zs.iter().find(|z| z.id == zid && zid != 0);
            let col = z.map(|z| z.c.as_str()).unwrap_or("#6b7785");
            let pc = pieces(&W::of(w));
            let ox = w.get("ox").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let oy = w.get("oy").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let (x, y, ww, hh) = (ox * k, oy * k, pc.bw as f64 * k, pc.bh as f64 * k);
            let lw = (3.0f64).max(fs / 4.0);
            let wn = match w.get("name").and_then(|v| v.as_str()) {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => "Wall".into(),
            };
            let _ = wi;
            let t = format!(
                "{wn} · {}",
                z.map(|z| z.name.as_str()).unwrap_or("No location")
            );
            let tw = ww.min(text::width_in(Face::Bold, &t, fs) + fs * 0.6);
            fill_rect(
                &mut pm,
                x,
                y,
                ww,
                hh,
                hexa(col, 0x66),
                Transform::identity(),
            );
            if let Some(r) = Rect::from_xywh(
                (x + lw / 2.0) as f32,
                (y + lw / 2.0) as f32,
                (ww - lw).max(0.1) as f32,
                (hh - lw).max(0.1) as f32,
            ) {
                let mut paint = Paint::default();
                paint.set_color(rgb(col));
                let st = Stroke {
                    width: lw as f32,
                    ..Default::default()
                };
                pm.stroke_path(
                    &PathBuilder::from_rect(r),
                    &paint,
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            fill_rect(&mut pm, x, y, tw, fs * 1.4, rgb(col), Transform::identity());
            text::draw_in(
                &mut pm,
                Face::Bold,
                &t,
                x + fs * 0.3,
                y + fs * 0.2 + fs * 0.63,
                fs,
                Color::WHITE,
                Align::Left,
                Some((x, y, tw, fs * 1.4)),
            );
        }
        let img = pm_rgb(&pm);
        let (bw, bh) = (ph - 2.0 * mg, pw - 2.0 * mg - 90.0);
        let sc = (bw / cw).min(bh / chh);
        let (iw, ih) = (cw * sc, chh * sc);
        let (x0, y0) = ((ph - iw) / 2.0, mg + 36.0);
        pg.text(
            &format!(
                "Location map{}",
                if p.cvs.len() > 1 {
                    format!(" - {}", c.name)
                } else {
                    String::new()
                }
            ),
            mg,
            mg + 12.0,
            15.0,
            true,
            "#000",
        );
        pg.text(
            "Where each LED wall is staged. The pull sheet has a block for each location.",
            mg,
            mg + 25.0,
            8.5,
            false,
            "#555",
        );
        place_img(&mut pg, &img, iw, ih, x0, y0, pw);
        let (mut lx, mut ly) = (mg, y0 + ih + 16.0);
        for (id, name, col) in z_list(p) {
            let n = c.walls.iter().filter(|w| zone_of(p, w) == id).count();
            let g = z_gear(p, id);
            if n == 0 && g.is_empty() {
                continue;
            }
            let t = format!(
                "{name}: {n} wall{}{}",
                if n == 1 { "" } else { "s" },
                if g.is_empty() {
                    String::new()
                } else {
                    format!(" + {}", g.join(", "))
                }
            );
            let tw = pdf_w(&t, 8.5, false) + 30.0;
            if lx + tw > ph - mg {
                lx = mg;
                ly += 14.0;
            }
            pg.fill(lx, ly, 9.0, 9.0, &col);
            pg.text(&t, lx + 13.0, ly + 8.0, 8.5, false, "#000");
            lx += tw;
        }
        pages.push(pg);
    }
}

/// pdfRows(): label / value rows from x to x + w, from y down to maxY; None when they did not all fit
fn pdf_rows(
    pg: &mut PdfPage,
    rows: &[Row],
    x: f64,
    mut y: f64,
    w: f64,
    max_y: f64,
    fs: f64,
) -> Option<f64> {
    let lw = (170.0f64).min(w * 0.38);
    let lh = fs * 1.3;
    for r in rows {
        if r.kind == RowKind::Head {
            if y + lh * 2.0 > max_y {
                return None;
            }
            pg.text(&r.k, x + 2.0, y + lh, fs + 1.0, true, "#0a6f80");
            y += lh + 4.0;
            continue;
        }
        let wn = r.kind == RowKind::Warn;
        let a = pdf_wrap(&r.k, fs, wn, lw - 6.0);
        let b = pdf_wrap(&r.v, fs, wn, w - lw - 6.0);
        let h = a.len().max(b.len()) as f64 * lh + 3.0;
        if y + h > max_y {
            return None;
        }
        if wn {
            pg.fill(x, y, w, h - 1.0, "#ffd400");
        }
        for (i, t) in a.iter().enumerate() {
            pg.text(t, x + 2.0, y + lh * (i + 1) as f64 - 1.0, fs, wn, "#000");
        }
        for (i, t) in b.iter().enumerate() {
            pg.text(
                t,
                x + lw + 4.0,
                y + lh * (i + 1) as f64 - 1.0,
                fs,
                wn,
                "#000",
            );
        }
        pg.line(x, y + h - 1.0, x + w, y + h - 1.0, "#cccccc", 0.3, 0.0);
        y += h;
    }
    Some(y)
}

/// wallPages(): a landscape page per LED wall (grouped by location): the wall cut from the canvas with its data and
/// power runs drawn, then its figures in two columns
fn wall_pages(
    p: &Project,
    pages: &mut Vec<PdfPage>,
    pw: f64,
    ph: f64,
    mg: f64,
    toc: &mut Vec<(String, usize)>,
) {
    let zl = z_list(p);
    let groups: Vec<Option<&(i64, String, String)>> = if zl.is_empty() {
        vec![None]
    } else {
        zl.iter().map(Some).collect()
    };
    let mut q = p.clone();
    for z in groups {
        let mut first = true;
        for (ci, c) in p.cvs.iter().enumerate() {
            let sel: Vec<usize> = (0..c.walls.len())
                .filter(|&wi| z.is_none_or(|z| zone_of(p, &c.walls[wi]) == z.0))
                .collect();
            if sel.is_empty() {
                continue;
            }
            if let Some(z) = z {
                if first {
                    toc.push((format!("   {}", z.1), pages.len() + 1));
                    first = false;
                }
            }
            let mut s2 = p.s.clone();
            s2.insert("showData".into(), proc_on(&p.s).into());
            s2.insert("showPow".into(), pd_on(&p.s).into());
            let full = pm_rgb(&crate::render(c, &s2, ci));
            q.ac = ci;
            let secs = sections(&q);
            for wi in sel {
                let w = &c.walls[wi];
                let st = totals(&W::of(w));
                let mut pg = PdfPage::new(ph, pw);
                if let Some(z) = z {
                    pg.fill(ph - mg - 120.0, mg, 120.0, 16.0, &z.2);
                    pg.text(&z.1, ph - mg - 115.0, mg + 11.5, 9.0, true, "#fff");
                }
                pg.text(
                    &format!("{}{}", nm(w, wi), cv_suffix(p, ci)),
                    mg,
                    mg + 12.0,
                    15.0,
                    true,
                    "#000",
                );
                let g = |k: &str| w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let pre = w.get("preset").and_then(|v| v.as_str()).unwrap_or("");
                pg.text(
                    &format!(
                        "{} × {} {pre} · {} × {} m · {} × {} px at X {}, Y {}",
                        js(g("cols")),
                        js(g("rows")),
                        fixed(st.mw, 2),
                        fixed(st.mh, 2),
                        st.pw,
                        st.ph,
                        js(g("ox")),
                        js(g("oy"))
                    ),
                    mg,
                    mg + 25.0,
                    8.5,
                    false,
                    "#555",
                );
                let (ox, oy) = (g("ox"), g("oy"));
                let (x0, y0) = (ox.max(0.0), oy.max(0.0));
                let (x1, y1) = (
                    (full.width() as f64).min(ox + st.pw as f64),
                    (full.height() as f64).min(oy + st.ph as f64),
                );
                let (bw, bh) = (ph - 2.0 * mg, (pw - 2.0 * mg) * 0.58);
                let mut top = mg + 34.0;
                if x1 > x0 && y1 > y0 {
                    let (sw, sh) = (x1 - x0, y1 - y0);
                    let sc = (bw / sw).min(bh / sh);
                    let k = (1.0f64).min(2400.0 / sw.max(sh));
                    let crop = imageops::crop_imm(
                        &full,
                        x0 as u32,
                        y0 as u32,
                        sw.ceil() as u32,
                        sh.ceil() as u32,
                    )
                    .to_image();
                    let img = shrink(&crop, k);
                    let (iw, ih) = (sw * sc, sh * sc);
                    place_img(&mut pg, &img, iw, ih, (ph - iw) / 2.0, top, pw);
                    top += ih + 10.0;
                } else {
                    pg.text(
                        "This wall is outside the canvas, so there is no picture of it.",
                        mg,
                        top + 12.0,
                        9.0,
                        false,
                        "#555",
                    );
                    top += 22.0;
                }
                let rows: Vec<Row> = secs
                    .iter()
                    .find(|x| x.key == format!("w{wi}"))
                    .map(|x| x.rows.clone())
                    .unwrap_or_default();
                let half = rows.len().div_ceil(2);
                let cw2 = (ph - 2.0 * mg - 16.0) / 2.0;
                let max_y = pw - mg - 12.0;
                let a = pdf_rows(&mut pg, &rows[..half], mg, top, cw2, max_y, 7.5);
                let b = pdf_rows(
                    &mut pg,
                    &rows[half..],
                    mg + cw2 + 16.0,
                    top,
                    cw2,
                    max_y,
                    7.5,
                );
                if a.is_none() || b.is_none() {
                    pg.text(
                        "More figures for this wall are in the spec sheet.",
                        mg,
                        pw - mg,
                        8.0,
                        true,
                        "#a05a00",
                    );
                }
                pages.push(pg);
            }
        }
    }
}

fn cid_col(pn: usize) -> [String; 3] {
    let t = tables().get("CIDCOL");
    let a = t.as_array().map(|a| a.len()).unwrap_or(1).max(1);
    let e = &t[(pn.max(1) - 1) % a];
    [0, 1, 2].map(|i| e[i].as_str().unwrap_or("#888888").to_string())
}

/// cidAny(): any canvas has tiles with a cabinet ID
pub fn cid_any(p: &Project) -> bool {
    proc_on(&p.s)
        && p.cvs
            .iter()
            .any(|c| cab_ids(&p.s, &c.walls).iter().any(|v| !v.is_empty()))
}

/// cidPages(): per wall a landscape map of the IDs, then the list in data order (portrait, two columns)
pub fn cid_pages(p: &Project, pages: &mut Vec<PdfPage>, pw: f64, ph: f64, mg: f64) {
    if !proc_on(&p.s) {
        return;
    }
    let fmt = p.get_s("cidFmt");
    let fmt = fmt.split(" (").next().unwrap_or("").to_string();
    let proc = p.get_s("proc");
    for (ci, c) in p.cvs.iter().enumerate() {
        let all = cab_ids(&p.s, &c.walls);
        for (wi, w) in c.walls.iter().enumerate() {
            let Some(ids) = all.get(wi).filter(|v| !v.is_empty()) else {
                continue;
            };
            let name = format!("{}{}", nm(w, wi), cv_suffix(p, ci));
            let pc = pieces(&W::of(w));
            let mut np: Vec<usize> = ids.iter().map(|x| x.p).collect();
            np.dedup();
            let npn = {
                let mut v = np.clone();
                v.sort();
                v.dedup();
                v.len()
            };
            let mut pg = PdfPage::new(ph, pw);
            pg.text(
                &format!("{name}: cabinet IDs"),
                mg,
                mg + 12.0,
                15.0,
                true,
                "#000",
            );
            pg.text(
                &format!(
                    "{} of {} tiles · {npn} port{} · {proc} · {fmt}",
                    ids.len(),
                    pc.list.len(),
                    if npn == 1 { "" } else { "s" }
                ),
                mg,
                mg + 25.0,
                8.5,
                false,
                "#555",
            );
            let (bw, bh) = (ph - 2.0 * mg, pw - 2.0 * mg - 44.0);
            let (ww, hh) = (pc.bw as f64, pc.bh as f64);
            let sc = (bw / ww).min(bh / hh);
            let (x0, y0) = ((ph - ww * sc) / 2.0, mg + 38.0);
            let by: std::collections::HashMap<usize, &tilesmith_core::wiring::Cab> = ids
                .iter()
                .filter_map(|x| pc.by.get(&x.e).map(|&i| (i, x)))
                .collect();
            for (qi, q) in pc.list.iter().enumerate() {
                let x = by.get(&qi);
                let col = x
                    .map(|x| cid_col(x.p))
                    .unwrap_or_else(|| [String::new(), "#999999".into(), "#f2f2f2".into()]);
                let (xx, yy, w2, h2) = (
                    x0 + q.x as f64 * sc,
                    y0 + q.y as f64 * sc,
                    q.w as f64 * sc,
                    q.h as f64 * sc,
                );
                pg.rect(xx, yy, w2, h2, Some(&col[2]), Some(&col[1]), 0.8);
                let t = x.map(|x| x.id.clone()).unwrap_or_else(|| "-".into());
                let mut fs = (h2 * 0.3).min(14.0);
                if pdf_w(&t, fs, true) > w2 * 0.86 {
                    fs = fs * w2 * 0.86 / pdf_w(&t, fs, true);
                }
                if fs >= 2.5 {
                    pg.text_c(&t, xx + w2 / 2.0, yy + h2 * 0.42, fs, true, "#000", 0.0);
                }
                if let Some(x) = x {
                    if fs * 0.5 >= 2.5 {
                        pg.text_c(
                            &format!("C{} R{}", x.col, x.row),
                            xx + w2 / 2.0,
                            yy + h2 * 0.42 + fs * 0.95,
                            fs * 0.5,
                            false,
                            "#333333",
                            0.0,
                        );
                    }
                }
            }
            // the cable of each port, and a badge where it starts
            let mut ports: Vec<(usize, Vec<&tilesmith_core::eng::Piece>)> = vec![];
            for x in ids.iter() {
                let Some(q) = pc.of(x.e) else { continue };
                match ports.last_mut() {
                    Some(a) if a.0 == x.p => a.1.push(q),
                    _ => ports.push((x.p, vec![q])),
                }
            }
            for (pn, t) in &ports {
                let col = cid_col(*pn);
                for i in 1..t.len() {
                    let (a, b) = (t[i - 1], t[i]);
                    pg.line(
                        x0 + (a.x as f64 + a.w as f64 * 0.94) * sc,
                        y0 + (a.y as f64 + a.h as f64 * 0.84) * sc,
                        x0 + (b.x as f64 + b.w as f64 * 0.94) * sc,
                        y0 + (b.y as f64 + b.h as f64 * 0.84) * sc,
                        &col[1],
                        0.7,
                        1.5,
                    );
                }
                let q = t[0];
                let s2 = (7.0f64).max((q.w.min(q.h)) as f64 * sc * 0.22);
                pg.fill(
                    x0 + q.x as f64 * sc + 1.5,
                    y0 + q.y as f64 * sc + 1.5,
                    s2 * 1.6,
                    s2,
                    &col[1],
                );
                pg.text_c(
                    &format!("P{pn}"),
                    x0 + q.x as f64 * sc + 1.5 + s2 * 0.8,
                    y0 + q.y as f64 * sc + 1.5 + s2 / 2.0,
                    s2 * 0.6,
                    true,
                    "#000",
                    0.0,
                );
            }
            pages.push(pg);
            // the list
            let hd = ["ID", "Proc.", "Port", "Tile", "Col.", "Row"];
            let cw = [0.0, 62.0, 94.0, 124.0, 152.0, 180.0];
            let col_w = (pw - 2.0 * mg - 20.0) / 2.0;
            let lh = 11.0;
            let pre = w.get("preset").and_then(|v| v.as_str()).unwrap_or("");
            let head = |lp: &mut PdfPage, col: usize, y: &mut f64| {
                let x = mg + col as f64 * (col_w + 20.0);
                lp.fill(x, *y, col_w, 13.0, "#222222");
                for (i, t) in hd.iter().enumerate() {
                    lp.text(t, x + 3.0 + cw[i], *y + 9.5, 7.5, true, "#fff");
                }
                *y += 13.0;
            };
            let new_page = |name: &str| {
                let mut lp = PdfPage::new(pw, ph);
                lp.text(
                    &format!("{name}: cabinet IDs in data order"),
                    mg,
                    mg + 12.0,
                    13.0,
                    true,
                    "#000",
                );
                lp.text(
                    &format!(
                        "{pre} · ID, processor, port on it, tile on that port's cable, column, row"
                    ),
                    mg,
                    mg + 24.0,
                    8.0,
                    false,
                    "#555",
                );
                lp
            };
            let mut lp = new_page(&name);
            let (mut col, mut y) = (0usize, mg + 36.0);
            head(&mut lp, col, &mut y);
            for x in ids.iter() {
                if y + lh > ph - mg {
                    if col == 0 {
                        col = 1;
                        y = mg + 36.0;
                        head(&mut lp, col, &mut y);
                    } else {
                        pages.push(std::mem::replace(&mut lp, new_page(&name)));
                        col = 0;
                        y = mg + 36.0;
                        head(&mut lp, col, &mut y);
                    }
                }
                let xx = mg + col as f64 * (col_w + 20.0);
                let cc = cid_col(x.p);
                lp.fill(xx, y + 1.0, 3.0, lh - 2.0, &cc[1]);
                let cells = [
                    x.id.clone(),
                    x.s.to_string(),
                    format!("P{}", x.ps),
                    x.k.to_string(),
                    x.col.to_string(),
                    format!("{}{}", x.row, if x.half { " ½" } else { "" }),
                ];
                for (i, t) in cells.iter().enumerate() {
                    lp.text(
                        t,
                        xx + 3.0 + cw[i] + if i == 0 { 3.0 } else { 0.0 },
                        y + 8.5,
                        8.0,
                        i == 0,
                        "#000",
                    );
                }
                lp.line(xx, y + lh, xx + col_w, y + lh, "#dddddd", 0.3, 0.0);
                y += lh;
            }
            pages.push(lp);
        }
    }
}

/// cidStickers(): one sticker per tile, on the label sheet set under Label printing options
fn cid_stickers(p: &Project, pages: &mut Vec<PdfPage>) {
    let mut l = vec![];
    if proc_on(&p.s) {
        for (ci, c) in p.cvs.iter().enumerate() {
            for (wi, ids) in cab_ids(&p.s, &c.walls).into_iter().enumerate() {
                let wall = format!("{}{}", nm(&c.walls[wi], wi), cv_suffix(p, ci));
                let model = c.walls[wi]
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                for x in ids {
                    l.push((x, wall.clone(), model.clone()));
                }
            }
        }
    }
    let g = tilesmith_core::labels::lbl_geom(p);
    let per = (g.c * g.r).max(1);
    let k = 72.0 / 25.4;
    let mut pg: Option<PdfPage> = None;
    for (i, (x, wall, model)) in l.iter().enumerate() {
        let j = i % per;
        if j == 0 {
            if let Some(q) = pg.take() {
                pages.push(q);
            }
            pg = Some(PdfPage {
                k,
                ..PdfPage::new(g.pw, g.ph)
            });
        }
        let pg = pg.as_mut().unwrap();
        let (c, r) = (j % g.c, j / g.c);
        let (l0, t0, w, h) = (
            g.x + c as f64 * (g.w + g.gx),
            g.y + r as f64 * (g.h + g.gy),
            g.w,
            g.h,
        );
        let col = cid_col(x.p);
        pg.clip(l0, t0, w, h);
        pg.fill(l0, t0, (w * 0.06).min(4.0), h, &col[1]);
        let mut fs = (h * 0.42).min(w * 0.2);
        if pdf_w(&x.id, fs, true) > w * 0.8 {
            fs = fs * w * 0.8 / pdf_w(&x.id, fs, true);
        }
        pg.text_c(&x.id, l0 + w / 2.0, t0 + h * 0.42, fs, true, "#000", 0.0);
        let mut s2 = (fs * 0.38).min(h * 0.16);
        let sub = format!("{wall} · C{} R{} · {model}", x.col, x.row);
        if pdf_w(&sub, s2, false) > w * 0.86 {
            s2 = s2 * w * 0.86 / pdf_w(&sub, s2, false);
        }
        pg.text_c(
            &sub,
            l0 + w / 2.0,
            t0 + h * 0.42 + fs * 0.8,
            s2,
            false,
            "#333333",
            0.0,
        );
        pg.unclip();
    }
    if let Some(q) = pg {
        pages.push(q);
    }
}

/// the cabinet ID sheet on its own (Save cabinet ID sheet): map and list pages, then the stickers if asked
pub fn cid_pdf(p: &Project, letter: bool) -> (Vec<u8>, usize) {
    let (pw, ph) = paper(letter);
    let mut pages = vec![];
    cid_pages(p, &mut pages, pw, ph, 36.0);
    if p.get_b("cidStk") {
        cid_stickers(p, &mut pages);
    }
    (pdf_build(&pages), pages.len())
}

/// pullPages(): one table per department with Need / Spare / Total and boxes to tick, a block per location
fn pull_pages(p: &Project, pages: &mut Vec<PdfPage>, pw: f64, ph: f64, mg: f64) {
    let d0 = pull_items(p, None);
    let cw = 42.0;
    let nx = pw - mg - cw * 6.0;
    let hds = ["NEED", "SPARE", "TOTAL", "PULLED", "LOADED", "BACK"];
    let show = p.get_s("bShow");
    let title = format!(
        "{}: pull sheet",
        if show.is_empty() { "TileSmith" } else { &show }
    );
    let sub = b_sub(p);
    let new_page = |pages: &mut Vec<PdfPage>, pg: &mut PdfPage, y: &mut f64, first: bool| {
        if !first {
            pages.push(std::mem::replace(pg, PdfPage::new(pw, ph)));
        }
        *y = mg;
        pg.text(&title, mg, *y + 14.0, 16.0, true, "#000");
        pg.text(&sub, mg, *y + 28.0, 8.5, false, "#555");
        *y += 42.0;
    };
    let hd = |pg: &mut PdfPage, y: &mut f64, d: &str| {
        pg.fill(mg, *y, pw - 2.0 * mg, 15.0, "#222222");
        pg.text(&d.to_uppercase(), mg + 5.0, *y + 10.5, 8.5, true, "#fff");
        for (i, t) in hds.iter().enumerate() {
            pg.text(
                t,
                nx + cw * i as f64 + cw - 4.0 - pdf_w(t, 7.0, true),
                *y + 10.5,
                7.0,
                true,
                "#fff",
            );
        }
        *y += 15.0;
    };
    let zl = z_list(p);
    let groups: Vec<(
        Option<(i64, String, String)>,
        Vec<(String, Vec<tilesmith_core::pull::Item>)>,
    )> = if zl.is_empty() {
        vec![(None, d0.clone())]
    } else {
        zl.into_iter()
            .map(|z| (Some(z.clone()), pull_items(p, Some(z.0))))
            .filter(|x| !x.1.is_empty())
            .collect()
    };
    let mut pg = PdfPage::new(pw, ph);
    let mut y = 0.0;
    new_page(pages, &mut pg, &mut y, true);
    for (z, d) in groups {
        if let Some((id, name, col)) = &z {
            if y + 60.0 > ph - mg - 30.0 {
                new_page(pages, &mut pg, &mut y, false);
            }
            pg.fill(mg, y, pw - 2.0 * mg, 20.0, col);
            pg.text(&name.to_uppercase(), mg + 6.0, y + 14.0, 11.0, true, "#fff");
            let nw = pull_walls(p, *id);
            if nw > 0 {
                let t = format!("{nw} LED wall{}", if nw == 1 { "" } else { "s" });
                pg.text(
                    &t,
                    pw - mg - 6.0 - pdf_w(&t, 8.5, false),
                    y + 13.5,
                    8.5,
                    false,
                    "#fff",
                );
            }
            y += 24.0;
        }
        for (dep, rows) in d {
            if y + 34.0 > ph - mg - 30.0 {
                new_page(pages, &mut pg, &mut y, false);
            }
            hd(&mut pg, &mut y, &dep);
            for (n, q, sp) in rows {
                let l = pdf_wrap(&n, 8.5, false, nx - mg - 10.0);
                let h = l.len() as f64 * 11.0 + 5.0;
                if y + h > ph - mg - 30.0 {
                    new_page(pages, &mut pg, &mut y, false);
                    hd(&mut pg, &mut y, &dep);
                }
                for (i, t) in l.iter().enumerate() {
                    pg.text(t, mg + 5.0, y + 11.0 * (i + 1) as f64, 8.5, false, "#000");
                }
                let cells = [
                    q.to_string(),
                    if sp != 0 {
                        sp.to_string()
                    } else {
                        String::new()
                    },
                    (q + sp).to_string(),
                ];
                for (i, t) in cells.iter().enumerate() {
                    pg.text(
                        t,
                        nx + cw * i as f64 + cw - 4.0 - pdf_w(t, 8.5, i == 2),
                        y + 11.0,
                        8.5,
                        i == 2,
                        "#000",
                    );
                }
                for i in 3..6 {
                    pg.rect(
                        nx + cw * i as f64 + cw / 2.0 - 4.5,
                        y + 3.5,
                        9.0,
                        9.0,
                        None,
                        Some("#333333"),
                        0.6,
                    );
                }
                pg.line(mg, y + h, pw - mg, y + h, "#cccccc", 0.4, 0.0);
                y += h;
            }
            y += 10.0;
        }
        y += 6.0;
    }
    if d0.is_empty() {
        pg.text(
            "Nothing to pull yet: add LED walls first.",
            mg,
            y + 12.0,
            10.0,
            false,
            "#000",
        );
    }
    pg.line(
        mg,
        ph - mg - 14.0,
        pw - mg,
        ph - mg - 14.0,
        "#999999",
        0.5,
        0.0,
    );
    pg.text(
        "Pulled by ______________   Checked by ______________   Returned by ______________",
        mg,
        ph - mg,
        8.5,
        false,
        "#555",
    );
    pages.push(pg);
}

/// binderFront(): the cover and the contents, drawn last so the contents know every page number
fn binder_front(
    p: &Project,
    pages: &mut [PdfPage],
    toc: &[(String, usize)],
    pw: f64,
    ph: f64,
    mg: f64,
    stamp: &str,
) {
    let n = pages.len();
    let (mut lst, mut w, mut t) = (vec![], 0, 0);
    for (ci, c) in p.cvs.iter().enumerate() {
        for (i, x) in c.walls.iter().enumerate() {
            w += 1;
            let n2 = pieces(&W::of(x)).list.len();
            t += n2;
            let g = |k: &str| js(x.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0));
            lst.push(format!(
                "{}{}: {} × {} {}, {n2} tiles",
                nm(x, i),
                cv_suffix(p, ci),
                g("cols"),
                g("rows"),
                x.get("preset").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    let cv = &mut pages[0];
    let mut y = ph * 0.3;
    let show = p.get_s("bShow");
    for s in pdf_wrap(
        if show.is_empty() {
            "LED wall binder"
        } else {
            &show
        },
        30.0,
        true,
        pw - 2.0 * mg,
    ) {
        cv.text(&s, mg, y, 30.0, true, "#000");
        y += 36.0;
    }
    let (v, d) = (p.get_s("bVenue"), p.get_s("bDate"));
    for s in [
        v,
        if d.is_empty() {
            String::new()
        } else {
            format!("Load-in {d}")
        },
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    {
        cv.text(&s, mg, y + 4.0, 14.0, false, "#333");
        y += 20.0;
    }
    y += 16.0;
    cv.line(mg, y, pw - mg, y, "#0a6f80", 1.5, 0.0);
    y += 22.0;
    cv.text(
        &format!("{w} LED wall{} · {t} tiles", if w == 1 { "" } else { "s" }),
        mg,
        y,
        11.0,
        true,
        "#000",
    );
    y += 18.0;
    for s in lst.iter().take(24) {
        cv.text(s, mg, y, 9.5, false, "#333");
        y += 13.0;
    }
    if lst.len() > 24 {
        cv.text(
            &format!("… and {} more", lst.len() - 24),
            mg,
            y,
            9.5,
            false,
            "#333",
        );
        y += 13.0;
    }
    y += 8.0;
    if proc_on(&p.s) {
        cv.text(
            &format!("Processor: {}", p.get_s("proc")),
            mg,
            y,
            9.5,
            false,
            "#333",
        );
        y += 13.0;
    }
    if pd_on(&p.s) {
        let ds: Vec<String> =
            p.s.get("dists")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .map(|d| {
                    let g = |k: &str| {
                        d.get(k)
                            .map(|v| {
                                v.as_str()
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| js(v.as_f64().unwrap_or(0.0)))
                            })
                            .unwrap_or_default()
                    };
                    format!(
                        "{} ({}, {} V circuits)",
                        g("name"),
                        if g("type") == "house" {
                            "house power".into()
                        } else {
                            g("sys")
                        },
                        g("cv")
                    )
                })
                .collect();
        cv.text(
            &format!("Power: {}", ds.join(", ")),
            mg,
            y,
            9.5,
            false,
            "#333",
        );
    }
    cv.text(
        &format!("Made with TileSmith · {stamp} · {n} pages"),
        mg,
        ph - mg,
        8.5,
        false,
        "#777",
    );
    let ct = &mut pages[1];
    ct.text("Contents", mg, mg + 20.0, 20.0, true, "#000");
    let mut yy = mg + 56.0;
    for (s, pn) in toc {
        ct.text(s, mg, yy, 12.0, false, "#000");
        let q = pn.to_string();
        ct.text(
            &q,
            pw - mg - pdf_w(&q, 12.0, false),
            yy,
            12.0,
            false,
            "#000",
        );
        ct.line(
            mg + pdf_w(s, 12.0, false) + 6.0,
            yy,
            pw - mg - pdf_w(&q, 12.0, false) - 6.0,
            yy,
            "#bbbbbb",
            0.5,
            1.5,
        );
        yy += 22.0;
    }
}

/// exportPDF(true): the show binder
pub fn export_binder(p: &Project, letter: bool, stamp: &str) -> Result<(Vec<u8>, usize), String> {
    let (pw, ph) = paper(letter);
    let mg = 36.0;
    let mut pages = vec![PdfPage::new(pw, ph), PdfPage::new(pw, ph)];
    let mut toc: Vec<(String, usize)> = vec![];
    let mark = |toc: &mut Vec<(String, usize)>, t: &str, n: usize| toc.push((t.to_string(), n + 1));
    mark(
        &mut toc,
        if p.cvs.len() > 1 {
            "Canvases"
        } else {
            "Canvas"
        },
        pages.len(),
    );
    for ci in 0..p.cvs.len() {
        pages.push(raster_page(p, ci, pw, ph, mg, stamp)?);
    }
    if !zones(p).is_empty() {
        mark(&mut toc, "Location map", pages.len());
        zone_map_pages(p, &mut pages, pw, ph, mg);
    }
    mark(&mut toc, "LED walls", pages.len());
    wall_pages(p, &mut pages, pw, ph, mg, &mut toc);
    if cid_any(p) {
        mark(&mut toc, "Cabinet IDs", pages.len());
        cid_pages(p, &mut pages, pw, ph, mg);
    }
    mark(&mut toc, "Pull sheet", pages.len());
    pull_pages(p, &mut pages, pw, ph, mg);
    mark(&mut toc, "Spec sheet", pages.len());
    spec_pages(&mut pages, &spec_sections(p), pw, ph, mg, stamp);
    let n0 = pages.len();
    label_pdf_pages(p, &mut pages);
    if pages.len() > n0 {
        toc.push(("Cable labels".into(), n0 + 1));
    }
    binder_front(p, &mut pages, &toc, pw, ph, mg, stamp);
    Ok((pdf_build(&pages), pages.len()))
}

/// the binder's file name: the show name made safe, then -binder-yyyymmdd.pdf
pub fn binder_name(p: &Project, ymd: &str) -> String {
    let show = p.get_s("bShow");
    let mut o = String::new();
    let mut run = false;
    for c in (if show.is_empty() {
        "TileSmith".to_string()
    } else {
        show
    })
    .chars()
    {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            o.push(c);
            run = false;
        } else if !run {
            o.push('_');
            run = true;
        }
    }
    let o: String = o.trim_matches('_').chars().take(40).collect();
    format!(
        "{}-binder-{ymd}.pdf",
        if o.is_empty() { "TileSmith".into() } else { o }
    )
}
