//! Export PDF: the full raster of each canvas and the spec sheet (every engineering figure), written by hand like
//! today's app (pdfBuild): the two built-in Helvetica fonts, each page's drawing commands and its JPEG image. Then the
//! cable labels.
use tilesmith_core::info::{js, Row, RowKind};
use tilesmith_core::Project;

/// Arial / Helvetica advance widths (1/1000 em) for each WinAnsi byte (Chromium's measures; 128-159 from the Helvetica metrics)
pub const W_REG: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
    0, 556, 278, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 278, 611, 278, 278, 222,
    222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 278, 500, 667, 278, 333, 556, 556,
    556, 556, 260, 556, 333, 737, 370, 556, 584, 0, 737, 552, 400, 549, 333, 333, 333, 576, 537,
    333, 333, 333, 365, 556, 834, 834, 834, 611, 667, 667, 667, 667, 667, 667, 1000, 722, 667, 667,
    667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722,
    667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 549, 611, 556, 556, 556, 556, 500, 556, 500,
];
pub const W_BOLD: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
    0, 556, 278, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 278, 611, 278, 278, 278,
    278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 278, 500, 667, 278, 333, 556, 556,
    556, 556, 280, 556, 333, 737, 370, 556, 584, 0, 737, 552, 400, 549, 333, 333, 333, 576, 556,
    333, 333, 333, 365, 556, 834, 834, 834, 611, 722, 722, 722, 722, 722, 722, 1000, 722, 667, 667,
    667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722,
    667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278,
    611, 611, 611, 611, 611, 611, 611, 549, 611, 611, 611, 611, 611, 556, 611, 556,
];

/// pdfStr(): the text as WinAnsi bytes (arrows and a few symbols spelled out, anything else outside Latin-1 as ?)
pub fn pdf_str(t: &str) -> Vec<u8> {
    let mut o = vec![];
    for ch in t.chars() {
        let x: Option<&str> = match ch {
            '→' => Some("->"),
            '←' => Some("<-"),
            '↘' => Some("v"),
            '↗' => Some("^"),
            '≥' => Some(">="),
            '≤' => Some("<="),
            '▾' => Some(""),
            '✕' => Some("x"),
            'ⓘ' => Some("i"),
            '−' => Some("-"),
            'Ω' => Some("Ohm"),
            '≈' => Some("~"),
            _ => None,
        };
        if let Some(x) = x {
            o.extend(x.bytes());
            continue;
        }
        let b = match ch {
            '–' => 0x96,
            '—' => 0x97,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '…' => 0x85,
            '•' => 0x95,
            '€' => 0x80,
            '™' => 0x99,
            c if (c as u32) < 32 => b' ',
            c if (c as u32) > 255 => b'?',
            c => c as u32 as u8,
        };
        o.push(b);
    }
    o
}

/// pdfW(t, f, bold): the width of the text in points at size f
pub fn pdf_w(t: &str, f: f64, bold: bool) -> f64 {
    let tb = if bold { &W_BOLD } else { &W_REG };
    pdf_str(t)
        .iter()
        .map(|&b| tb[b as usize] as f64)
        .sum::<f64>()
        / 1000.0
        * f
}

fn pdf_esc(t: &str) -> String {
    let mut o = String::new();
    for b in pdf_str(t) {
        match b {
            b'\\' | b'(' | b')' => {
                o.push('\\');
                o.push(b as char);
            }
            32..=126 => o.push(b as char),
            _ => o += &format!("\\{:03o}", b),
        }
    }
    o
}

/// pdfN(): a number with at most 3 decimals
pub fn pdf_n(v: f64) -> String {
    js((v * 1000.0).round() / 1000.0)
}

fn pdf_c(c: &str) -> String {
    let h = c.trim_start_matches('#');
    let h: String = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect()
    } else {
        h.to_string()
    };
    let v = |i: usize| {
        u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    format!("{} {} {}", pdf_n(v(0)), pdf_n(v(2)), pdf_n(v(4)))
}

/// one page: size in points (times k), its drawing commands and an optional JPEG
pub struct PdfPage {
    pub w: f64,
    pub h: f64,
    pub k: f64,
    pub o: Vec<String>,
    /// width, height, JPEG bytes
    pub img: Option<(u32, u32, Vec<u8>)>,
}

impl PdfPage {
    pub fn new(w: f64, h: f64) -> PdfPage {
        PdfPage {
            w,
            h,
            k: 1.0,
            o: vec![],
            img: None,
        }
    }
    fn x(&self, x: f64) -> String {
        pdf_n(x * self.k)
    }
    fn y(&self, y: f64) -> String {
        pdf_n(self.h * self.k - y * self.k)
    }
    pub fn rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<&str>,
        stroke: Option<&str>,
        lw: f64,
    ) {
        if let Some(f) = fill {
            self.o.push(format!("{} rg", pdf_c(f)));
        }
        if let Some(s) = stroke {
            self.o.push(format!(
                "{} RG {} w",
                pdf_c(s),
                pdf_n(if lw > 0.0 { lw } else { 0.2 } * self.k)
            ));
        }
        let op = match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            _ => "S",
        };
        let s = format!(
            "{} {} {} {} re {op}",
            self.x(x),
            self.y(y + h),
            pdf_n(w * self.k),
            pdf_n(h * self.k)
        );
        self.o.push(s);
    }
    pub fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) {
        self.rect(x, y, w, h, Some(c), None, 0.0)
    }
    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, col: &str, lw: f64, dash: f64) {
        let d = if dash > 0.0 {
            format!(" [{}] 0 d", pdf_n(dash * self.k))
        } else {
            String::new()
        };
        self.o
            .push(format!("{} RG {} w{d}", pdf_c(col), pdf_n(lw * self.k)));
        let s = format!(
            "{} {} m {} {} l S{}",
            self.x(x1),
            self.y(y1),
            self.x(x2),
            self.y(y2),
            if dash > 0.0 { " [] 0 d" } else { "" }
        );
        self.o.push(s);
    }
    pub fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let s = format!(
            "q {} {} {} {} re W n",
            self.x(x),
            self.y(y + h),
            pdf_n(w * self.k),
            pdf_n(h * self.k)
        );
        self.o.push(s);
    }
    pub fn unclip(&mut self) {
        self.o.push("Q".into());
    }
    /// text with its baseline starting at (x, y); theta = reading direction in degrees, counter-clockwise
    pub fn text_r(
        &mut self,
        t: &str,
        x: f64,
        y: f64,
        size: f64,
        bold: bool,
        col: &str,
        theta: f64,
    ) {
        if t.is_empty() {
            return;
        }
        let r = theta.to_radians();
        let (c, s) = (r.cos(), r.sin());
        let l = format!(
            "BT /{} {} Tf {} rg {} {} {} {} {} {} Tm ({}) Tj ET",
            if bold { "F2" } else { "F1" },
            pdf_n(size * self.k),
            pdf_c(col),
            pdf_n(c),
            pdf_n(s),
            pdf_n(-s),
            pdf_n(c),
            self.x(x),
            self.y(y),
            pdf_esc(t)
        );
        self.o.push(l);
    }
    pub fn text(&mut self, t: &str, x: f64, y: f64, size: f64, bold: bool, col: &str) {
        self.text_r(t, x, y, size, bold, col, 0.0)
    }
    /// text centred on (cx, cy) (the middle of the capital letters)
    pub fn text_c(
        &mut self,
        t: &str,
        cx: f64,
        cy: f64,
        size: f64,
        bold: bool,
        col: &str,
        theta: f64,
    ) {
        let r = theta.to_radians();
        let w = pdf_w(t, size, bold);
        let (dx, dy, ux, uy) = (r.cos(), -r.sin(), -r.sin(), -r.cos());
        self.text_r(
            t,
            cx - dx * w / 2.0 - ux * 0.358 * size,
            cy - dy * w / 2.0 - uy * 0.358 * size,
            size,
            bold,
            col,
            theta,
        )
    }
}

/// pdfWrap(t, f, bold, maxW): splits text into lines that fit maxW points at size f, breaking very long words
pub fn pdf_wrap(t: &str, f: f64, bold: bool, max_w: f64) -> Vec<String> {
    let fit = |w: &str| pdf_w(w, f, bold) <= max_w;
    let mut l: Vec<String> = vec![];
    let mut cur = String::new();
    // String(t).split(/\s+/): a leading or trailing space gives an empty word
    let words: Vec<&str> = if t.is_empty() {
        vec![""]
    } else {
        t.split(char::is_whitespace)
            .filter(|_| true)
            .collect::<Vec<_>>()
    };
    let words = collapse(words);
    for w in words {
        let x = if cur.is_empty() {
            w.to_string()
        } else {
            format!("{cur} {w}")
        };
        if fit(&x) {
            cur = x;
            continue;
        }
        if !cur.is_empty() {
            l.push(cur);
        }
        cur = w.to_string();
        while !fit(&cur) && cur.chars().count() > 1 {
            let ch: Vec<char> = cur.chars().collect();
            let mut i = ch.len() - 1;
            while i > 1 && !fit(&ch[..i].iter().collect::<String>()) {
                i -= 1;
            }
            l.push(ch[..i].iter().collect());
            cur = ch[i..].iter().collect();
        }
    }
    if !cur.is_empty() || l.is_empty() {
        l.push(cur);
    }
    l
}

// runs of whitespace split once (split(/\s+/)), keeping the empty first/last words a leading/trailing space makes
fn collapse(v: Vec<&str>) -> Vec<&str> {
    let n = v.len();
    v.into_iter()
        .enumerate()
        .filter(|(i, w)| !w.is_empty() || *i == 0 || *i == n - 1)
        .map(|(_, w)| w)
        .collect()
}

/// pdfBuild(pages): the PDF file
pub fn pdf_build(pages: &[PdfPage]) -> Vec<u8> {
    enum Obj {
        S(String),
        St(String, Vec<u8>),
    }
    let mut objs: Vec<Obj> = (0..4).map(|_| Obj::S(String::new())).collect();
    let mut kids = vec![];
    for pg in pages {
        let mut im = String::new();
        if let Some((w, h, b)) = &pg.img {
            objs.push(Obj::St(format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", b.len()), b.clone()));
            im = format!("/XObject << /Im1 {} 0 R >>", objs.len());
        }
        let cs = pg.o.join("\n").into_bytes();
        objs.push(Obj::St(format!("<< /Length {} >>", cs.len()), cs));
        let c = objs.len();
        objs.push(Obj::S(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {c} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R >> {im} >> >>", pdf_n(pg.w * pg.k), pdf_n(pg.h * pg.k))));
        kids.push(objs.len());
    }
    objs[0] = Obj::S("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs[1] = Obj::S(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.iter()
            .map(|k| format!("{k} 0 R"))
            .collect::<Vec<_>>()
            .join(" "),
        kids.len()
    ));
    objs[2] = Obj::S(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    objs[3] = Obj::S(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .into(),
    );
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut off = vec![];
    for (i, o) in objs.iter().enumerate() {
        off.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        match o {
            Obj::S(s) => out.extend(s.bytes()),
            Obj::St(d, b) => {
                out.extend(format!("{d}\nstream\n").bytes());
                out.extend(b);
                out.extend(b"\nendstream");
            }
        }
        out.extend(b"\nendobj\n");
    }
    let xr = out.len();
    let mut t = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for v in off {
        t += &format!("{v:010} 00000 n \n");
    }
    t += &format!("trailer\n<< /Size {} /Root 1 0 R /Info << /Title (TileSmith) /Producer (TileSmith) >> >>\nstartxref\n{xr}\n%%EOF\n", objs.len() + 1);
    out.extend(t.bytes());
    out
}

/// page size in points: US Letter or A4
pub fn paper(letter: bool) -> (f64, f64) {
    if letter {
        (612.0, 792.0)
    } else {
        (595.28, 841.89)
    }
}

/// specSections() for every canvas, with the LED Tiles section first and Power distribution last: the spec sheet
pub fn spec_sections(p: &Project) -> Vec<(String, Vec<Row>)> {
    let mut q = p.clone();
    let multi = p.cvs.len() > 1;
    let mut out = vec![];
    let mut tiles = None;
    let mut dist = None;
    for ci in 0..p.cvs.len() {
        q.ac = ci;
        let pre = if multi {
            format!("{}: ", p.cvs[ci].name)
        } else {
            String::new()
        };
        for s in tilesmith_core::info::sections(&q) {
            match s.key.as_str() {
                "tiles" => {
                    tiles.get_or_insert(s.rows);
                }
                "dist" => {
                    dist.get_or_insert(s.rows);
                }
                "zones" => {}
                "canvas" => out.push((format!("{pre}Entire canvas"), s.rows)),
                _ => out.push((format!("{pre}{}", s.title), s.rows)),
            }
        }
    }
    let mut v = vec![("LED Tiles".to_string(), tiles.unwrap_or_default())];
    v.extend(out);
    if let Some(d) = dist {
        v.push(("Power distribution".into(), d));
    }
    v
}

/// the spec sheet pages (the first one titled)
pub fn spec_pages(
    pages: &mut Vec<PdfPage>,
    secs: &[(String, Vec<Row>)],
    pw: f64,
    ph: f64,
    mg: f64,
    stamp: &str,
) {
    let (lw, fs, lh) = (190.0, 8.5, 11.0);
    let vw = pw - 2.0 * mg - lw - 10.0;
    let mut pg = PdfPage::new(pw, ph);
    pg.text(
        "TileSmith - LED Wall Spec",
        mg,
        mg + 12.0,
        16.0,
        true,
        "#000",
    );
    pg.text(stamp, mg, mg + 25.0, 8.5, false, "#555");
    let mut y = mg + 38.0;
    let np = |pages: &mut Vec<PdfPage>, pg: &mut PdfPage, y: &mut f64| {
        pages.push(std::mem::replace(pg, PdfPage::new(pw, ph)));
        *y = mg;
    };
    for (title, rows) in secs {
        if y + 40.0 > ph - mg {
            np(pages, &mut pg, &mut y);
        }
        pg.fill(mg, y, pw - 2.0 * mg, 17.0, "#dfe8ea");
        pg.text(title, mg + 5.0, y + 12.0, 11.0, true, "#000");
        y += 21.0;
        for r in rows {
            if r.kind == RowKind::Head {
                if y + 30.0 > ph - mg {
                    np(pages, &mut pg, &mut y);
                }
                pg.text(&r.k, mg + 4.0, y + 12.0, 9.5, true, "#0a6f80");
                y += 17.0;
                continue;
            }
            let wn = r.kind == RowKind::Warn;
            let a = pdf_wrap(&r.k, fs, wn, lw - 8.0);
            let v = pdf_wrap(&r.v, fs, wn, vw);
            let hh = a.len().max(v.len()) as f64 * lh + 5.0;
            if y + hh > ph - mg {
                np(pages, &mut pg, &mut y);
            }
            if wn {
                pg.fill(mg, y, pw - 2.0 * mg, hh - 1.0, "#ffd400");
            }
            for (i, t) in a.iter().enumerate() {
                pg.text(t, mg + 4.0, y + lh * (i + 1) as f64, fs, wn, "#000");
            }
            for (i, t) in v.iter().enumerate() {
                pg.text(t, mg + lw + 6.0, y + lh * (i + 1) as f64, fs, wn, "#000");
            }
            pg.line(mg, y + hh - 1.0, pw - mg, y + hh - 1.0, "#cccccc", 0.4, 0.0);
            y += hh;
        }
        y += 8.0;
    }
    pages.push(pg);
}

/// the full raster of canvas `ci` on a landscape page
pub fn raster_page(
    p: &Project,
    ci: usize,
    pw: f64,
    ph: f64,
    mg: f64,
    stamp: &str,
) -> Result<PdfPage, String> {
    let c = &p.cvs[ci];
    let pm = crate::render(c, &p.s, ci);
    let (mw, mh) = (pm.width(), pm.height());
    let mut rgb = Vec::with_capacity((mw * mh * 3) as usize);
    for px in pm.pixels() {
        let q = px.demultiply();
        rgb.extend([q.red(), q.green(), q.blue()]);
    }
    let mut jpg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 92)
        .encode(&rgb, mw, mh, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    let mut pg = PdfPage::new(ph, pw);
    let (w, hh) = (ph - 2.0 * mg, pw - 2.0 * mg - 34.0);
    let sc = (w / mw as f64).min(hh / mh as f64);
    let (iw, ih) = (mw as f64 * sc, mh as f64 * sc);
    let (x0, y0) = ((ph - iw) / 2.0, mg + 22.0);
    pg.text(
        &format!(
            "TileSmith - full raster{}",
            if p.cvs.len() > 1 {
                format!(" - {}", c.name)
            } else {
                String::new()
            }
        ),
        mg,
        mg + 10.0,
        14.0,
        true,
        "#000",
    );
    let n = c.walls.len();
    pg.text(
        &format!(
            "{} x {} px, {n} wall{}, {stamp}",
            c.cw,
            c.ch,
            if n == 1 { "" } else { "s" }
        ),
        mg,
        mg + 22.0,
        8.5,
        false,
        "#555",
    );
    pg.img = Some((mw, mh, jpg));
    pg.o.push(format!(
        "q {} 0 0 {} {} {} cm /Im1 Do Q",
        pdf_n(iw),
        pdf_n(ih),
        pdf_n(x0),
        pdf_n(pw - (y0 + 14.0) - ih)
    ));
    pg.rect(x0, y0 + 14.0, iw, ih, None, Some("#888"), 0.5);
    Ok(pg)
}

/// exportPDF(): the full raster of every canvas, then the spec sheet
pub fn export_pdf(p: &Project, letter: bool, stamp: &str) -> Result<(Vec<u8>, usize), String> {
    let (pw, ph) = paper(letter);
    let mg = 36.0;
    let mut pages = vec![];
    for ci in 0..p.cvs.len() {
        pages.push(raster_page(p, ci, pw, ph, mg, stamp)?);
    }
    spec_pages(&mut pages, &spec_sections(p), pw, ph, mg, stamp);
    label_pdf_pages(p, &mut pages);
    Ok((pdf_build(&pages), pages.len()))
}

use tilesmith_core::labels::{
    label_list_all, label_pages, lbl_geom, lbl_ink, lbl_tint, Label, LBLFLG, LBLLAY,
};

#[derive(Clone, Copy, Default)]
struct PanelOpt {
    mirror: bool,
    textless: bool,
    plain: bool,
}

/// where a panel sits on the page: left, top, width, height and whether it is upside down
struct Tr {
    l: f64,
    t: f64,
    w: f64,
    h: f64,
    rot: bool,
}

struct Flag {
    c: String,
    t: String,
    s: String,
}

/// lblPanelPdf(): one half of a cable label: the colour flag and wall mark, the big ID and the route lines
fn lbl_panel_pdf(
    p: &Project,
    pg: &mut PdfPage,
    x: &Label,
    pw: f64,
    h: f64,
    o: PanelOpt,
    tr: &Tr,
    ink: &str,
) {
    let st = LBLFLG
        .iter()
        .position(|f| *f == p.get_s("lblFlag"))
        .unwrap_or(0);
    let pad = (1.5f64).min(h * 0.06);
    let (mut tx0, mut ty0, mut tw, mut th_) = (pad, pad, pw - 2.0 * pad, h - 2.0 * pad);
    let colr = p.get_b("lblColor");
    let fl = (colr && !o.plain && !x.fill).then(|| Flag {
        c: x.col.clone(),
        t: x.ft.clone(),
        s: x.fs.clone(),
    });
    let wl = (colr && !o.plain && x.wall_on).then(|| Flag {
        c: x.wall.col.clone(),
        t: x.wall.name.clone(),
        s: format!("W{}", x.wall.i + 1),
    });
    let has_fl = fl.is_some();
    let it: Vec<(Flag, bool)> = fl
        .map(|f| (f, true))
        .into_iter()
        .chain(wl.map(|f| (f, false)))
        .collect();
    let n = it.len();
    // blocks: x, y, w, h, flag index, kind
    let mut b: Vec<(f64, f64, f64, f64, usize, char)> = vec![];
    if n > 0 {
        if o.textless {
            if st == 0 {
                let mut cx = 0.0;
                let ws: &[f64] = if n == 2 { &[0.58, 0.42] } else { &[1.0] };
                for i in 0..n {
                    b.push((cx, 0.0, pw * ws[i], h, i, 'v'));
                    cx += pw * ws[i];
                }
            } else if st == 1 {
                let bh = h / n as f64;
                for i in 0..n {
                    b.push((0.0, i as f64 * bh, pw, bh, i, 'h'));
                }
            } else {
                let bh = h / n as f64;
                let q = pw.min(bh);
                for i in 0..n {
                    b.push(((pw - q) / 2.0, i as f64 * bh + (bh - q) / 2.0, q, q, i, 'q'));
                }
            }
        } else if st == 0 {
            let mut cx = 0.0;
            for (i, (_, is_fl)) in it.iter().enumerate() {
                let bw = pw
                    * if n == 2 {
                        if *is_fl && has_fl {
                            0.2
                        } else {
                            0.14
                        }
                    } else {
                        0.26
                    };
                b.push((cx, 0.0, bw, h, i, 'v'));
                cx += bw;
            }
            (tx0, ty0, tw, th_) = (cx + pad, pad, pw - cx - 2.0 * pad, h - 2.0 * pad);
        } else if st == 1 {
            let bh = h * 0.17;
            for i in 0..n {
                b.push((0.0, if i > 0 { h - bh } else { 0.0 }, pw, bh, i, 'h'));
            }
            (tx0, ty0, tw, th_) = (pad, bh + pad, pw - 2.0 * pad, h - bh * n as f64 - 2.0 * pad);
        } else {
            let q = (h * 0.36).min(pw * 0.3);
            for i in 0..n {
                b.push((0.0, if i > 0 { h - q } else { 0.0 }, q, q, i, 'q'));
            }
            (tx0, ty0, tw, th_) = (q + pad, pad, pw - q - 2.0 * pad, h - 2.0 * pad);
        }
    }
    let fx = |bx: f64, bw: f64| if o.mirror { pw - bx - bw } else { bx };
    let th = |a: f64| if tr.rot { a + 180.0 } else { a };
    let pt = |lx: f64, ly: f64| {
        if tr.rot {
            (tr.l + tr.w - lx, tr.t + tr.h - ly)
        } else {
            (tr.l + lx, tr.t + ly)
        }
    };
    for (bx, by, bw, bh, i, k) in b {
        let m = &it[i].0;
        let x0 = fx(bx, bw);
        let (a, c) = (pt(x0, by), pt(x0 + bw, by + bh));
        let (rx, ry) = (a.0.min(c.0), a.1.min(c.1));
        pg.fill(rx, ry, bw, bh, &m.c);
        let t = if k == 'q' { &m.s } else { &m.t };
        let len = (t.encode_utf16().count() as f64).max(3.0);
        let f0 = match k {
            'v' => (bw * 0.62).min(bh * 0.9 / (len * 0.62)),
            'h' => (bh * 0.7).min(bw * 0.9 / (len * 0.62)),
            _ => bw.min(bh) * 0.6,
        };
        let mx = if k == 'v' { bh * 0.95 } else { bw * 0.95 };
        let f = f0.min(f0 * mx / pdf_w(t, f0, true).max(0.01));
        let cc = pt(x0 + bw / 2.0, by + bh / 2.0);
        pg.text_c(
            t,
            cc.0,
            cc.1,
            f,
            true,
            lbl_ink(&m.c),
            th(if k == 'v' { 90.0 } else { 0.0 }),
        );
        let ms = m.s.as_bytes();
        if ms.len() > 1 && ms[0] == b'W' && ms[1].is_ascii_digit() {
            pg.rect(
                rx + 0.225,
                ry + 0.225,
                bw - 0.45,
                bh - 0.45,
                None,
                Some("#ffffff"),
                0.45,
            );
        }
    }
    if o.textless {
        return;
    }
    let tx = fx(tx0, tw);
    let lf = (1.7f64).max((h * 0.1).min(tw * 0.075));
    let tg = lf * 0.85;
    let ln = |t: &str| t.encode_utf16().count() as f64;
    let big_f = (3.0f64).max(
        (h * 0.4)
            .min(tw * 0.85 / (2.6f64).max(ln(&x.big) * 0.62))
            .min((th_ - tg * 1.3 - 3.0 * lf * 1.25) / 1.05),
    );
    let fit = |t: &str, f0: f64| (1.4f64).max(f0.min(tw / ((4.0f64).max(ln(t)) * 0.52)));
    let clamp_w = |t: &str, f: f64, b: bool| f.min(f * tw / pdf_w(t, f, b).max(0.01));
    let base = |top: f64, lh: f64, f: f64| top + (lh - 1.117 * f) / 2.0 + 0.905 * f;
    let mut y = ty0;
    let dk = if x.kind == 'd' { "DATA" } else { "POWER" };
    let full = format!("{dk} {}", x.tag);
    let tgf = clamp_w(&full, fit(&full, tg), true);
    {
        let a = pt(tx, base(y, tgf * 1.15, tgf));
        let wd = pdf_w(&format!("{dk} "), tgf, true);
        let r = th(0.0).to_radians();
        pg.text_r(dk, a.0, a.1, tgf, true, ink, th(0.0));
        pg.text_r(
            &x.tag,
            a.0 + r.cos() * wd,
            a.1 - r.sin() * wd,
            tgf,
            false,
            ink,
            th(0.0),
        );
    }
    y += tgf * 1.15;
    let bf = clamp_w(&x.big, big_f, true);
    let a = pt(tx, base(y, big_f * 1.05, bf));
    pg.text_r(&x.big, a.0, a.1, bf, true, ink, th(0.0));
    y += big_f * 1.05;
    for t in &x.lines {
        let f = clamp_w(t, fit(t, lf), false);
        let a = pt(tx, base(y, lf * 1.25, f));
        pg.text_r(t, a.0, a.1, f, false, ink, th(0.0));
        y += lf * 1.25;
    }
}

/// the cable labels, one PDF page per label sheet, sized like the sheet itself
pub fn label_pdf_pages(p: &Project, pages: &mut Vec<PdfPage>) {
    let l = label_list_all(p);
    if l.is_empty() {
        return;
    }
    let g = lbl_geom(p);
    let lay = LBLLAY
        .iter()
        .position(|x| *x == p.get_s("lblLayout"))
        .unwrap_or(0);
    let k = 72.0 / 25.4;
    let colr = p.get_b("lblColor");
    for cells in label_pages(p, &l) {
        let mut pg = PdfPage {
            k,
            ..PdfPage::new(g.pw, g.ph)
        };
        for (i, x) in cells.iter().enumerate() {
            let Some(x) = x else { continue };
            let (c, r) = (i % g.c, i / g.c);
            let left = g.x + c as f64 * (g.w + g.gx);
            let top = g.y + r as f64 * (g.h + g.gy);
            let (w, h) = (g.w, g.h);
            let fill = x.fill && colr;
            let ink = if fill { lbl_ink(&x.col) } else { "#000" };
            pg.clip(left, top, w, h);
            if fill {
                pg.fill(left, top, w, h, &x.col);
            } else if x.tint {
                pg.fill(left, top, w, h, &lbl_tint(&x.wall.col));
            }
            let pn = |pg: &mut PdfPage, l: f64, pw: f64, o: PanelOpt, rot: bool| {
                lbl_panel_pdf(
                    p,
                    pg,
                    x,
                    pw,
                    h,
                    o,
                    &Tr {
                        l: left + l,
                        t: top,
                        w: pw,
                        h,
                        rot,
                    },
                    ink,
                )
            };
            if lay == 2 {
                let t = (w * 0.2).min(h * 1.1);
                pn(
                    &mut pg,
                    0.0,
                    t,
                    PanelOpt {
                        textless: true,
                        ..Default::default()
                    },
                    false,
                );
                pn(
                    &mut pg,
                    t,
                    w - 2.0 * t,
                    PanelOpt {
                        plain: true,
                        ..Default::default()
                    },
                    false,
                );
                pn(
                    &mut pg,
                    w - t,
                    t,
                    PanelOpt {
                        textless: true,
                        mirror: true,
                        ..Default::default()
                    },
                    false,
                );
            } else {
                pn(&mut pg, 0.0, w / 2.0, PanelOpt::default(), false);
                pn(
                    &mut pg,
                    w / 2.0,
                    w / 2.0,
                    PanelOpt {
                        mirror: lay == 0,
                        ..Default::default()
                    },
                    lay == 1,
                );
                pg.line(
                    left + w / 2.0,
                    top,
                    left + w / 2.0,
                    top + h,
                    "#888888",
                    0.2,
                    1.0,
                );
            }
            pg.unclip();
        }
        pages.push(pg);
    }
}

/// the label sheets on their own (Print labels)
pub fn labels_pdf(p: &Project) -> (Vec<u8>, usize) {
    let mut pages = vec![];
    label_pdf_pages(p, &mut pages);
    (pdf_build(&pages), pages.len())
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn wrap_and_text() {
        assert_eq!(pdf_wrap("", 10.0, false, 50.0), vec![""]);
        assert_eq!(pdf_wrap("aaa bbb", 10.0, false, 1000.0), vec!["aaa bbb"]);
        assert_eq!(
            pdf_wrap("aaaa bbbb", 10.0, false, 30.0),
            vec!["aaaa", "bbbb"]
        );
        assert_eq!(pdf_esc("a(b) 3 × 4 → é"), "a\\(b\\) 3 \\327 4 -> \\351");
        assert_eq!(pdf_n(1.23456), "1.235");
    }
}
