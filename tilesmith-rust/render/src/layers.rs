//! Export layers (lyrSVG / lyrPSD in today's app): the pixel map as one file per canvas with the background, test
//! pattern, tile grid, tile labels, data paths and power paths on separate layers, written by hand (no libraries).
//! Here every layer is a picture, in the SVG too.
use crate::{render_layers, L_BG, L_DATA, L_GRID, L_LAB, L_PAT, L_POW};
use base64::Engine;
use tilesmith_core::power::pd_on;
use tilesmith_core::wiring::proc_on;
use tilesmith_core::Project;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// LYRS: key, name, bit; bottom to top
pub const LYRS: [(&str, &str, u8); 6] = [
    ("bg", "Background", L_BG),
    ("pat", "Test pattern", L_PAT),
    ("grid", "Tile grid", L_GRID),
    ("lab", "Tile labels", L_LAB),
    ("data", "Data paths", L_DATA),
    ("pow", "Power paths", L_POW),
];

fn is_shade(p: &str) -> bool {
    p.starts_with("tileshade")
}

/// lyrAvail(): the layers there is something to put in for the selected canvas: background, pattern and grid always;
/// labels, data and power paths only when switched on and present
pub fn lyr_avail(p: &Project) -> Vec<&'static str> {
    let s = &p.s;
    LYRS.iter()
        .filter(|(k, _, _)| match *k {
            "lab" => {
                p.get_b("ids")
                    || p.get_b("addr")
                    || p.get_b("mm")
                    || p.get_b("tpos")
                    || p.canvas().walls.iter().any(|w| {
                        w.get("pat")
                            .and_then(|v| v.as_str())
                            .is_some_and(|x| is_shade(x) && x != "tileshade-clean")
                    })
            }
            "data" => p.get_b("showData") && proc_on(s),
            "pow" => p.get_b("showPow") && pd_on(s),
            _ => true,
        })
        .map(|x| x.0)
        .collect()
}

/// why a layer cannot be picked
pub fn lyr_why(k: &str) -> &'static str {
    match k {
        "data" => "turn on Data to include",
        "pow" => "turn on Power to include",
        _ => "nothing shown",
    }
}

fn lyr_name(k: &str) -> &'static str {
    LYRS.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or("")
}

/// a layer: name, layer key and wall (a leaf), or a folder
enum L {
    Leaf(String, &'static str, Option<usize>),
    Folder(String, Vec<L>),
}

/// lyrTree(): the layers, top first; grouping A by type, B a folder per wall, C type folders with wall layers
fn lyr_tree(p: &Project, ci: usize, keys: &[&'static str], grp: &str) -> Vec<L> {
    let walls = &p.cvs[ci].walls;
    let ks: Vec<&'static str> = keys.iter().copied().filter(|k| *k != "bg").rev().collect();
    let wn = |i: usize| match walls[i].get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("Wall {}", i + 1),
    };
    let ws: Vec<usize> = (0..walls.len()).rev().collect();
    let mut l = vec![];
    if grp == "B" && !walls.is_empty() {
        for &i in &ws {
            l.push(L::Folder(
                wn(i),
                ks.iter()
                    .map(|k| L::Leaf(lyr_name(k).into(), k, Some(i)))
                    .collect(),
            ));
        }
    } else if grp == "C" && !walls.is_empty() {
        for k in &ks {
            l.push(L::Folder(
                lyr_name(k).into(),
                ws.iter().map(|&i| L::Leaf(wn(i), k, Some(i))).collect(),
            ));
        }
    } else {
        for k in &ks {
            l.push(L::Leaf(lyr_name(k).into(), k, None));
        }
    }
    if keys.contains(&"bg") {
        l.push(L::Leaf("Background".into(), "bg", None));
    }
    l
}

fn draw(p: &Project, ci: usize, k: &str, wi: Option<usize>) -> Pixmap {
    let bit = LYRS.iter().find(|x| x.0 == k).map(|x| x.2).unwrap_or(0);
    render_layers(&p.cvs[ci], &p.s, ci, bit, wi)
}

fn x(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// lyrSVG(): one Inkscape layer per chosen layer, each an embedded PNG
pub fn lyr_svg(p: &Project, ci: usize, keys: &[&'static str], grp: &str) -> Vec<u8> {
    let c = &p.cvs[ci];
    let (w, h) = (c.cw.max(1), c.ch.max(1));
    let mut ids: Vec<String> = vec![];
    let mut lid = |n: &str| {
        let mut b = String::new();
        let mut run = false;
        for ch in n.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                b.push(ch);
                run = false;
            } else if !run {
                b.push('_');
                run = true;
            }
        }
        if b.chars()
            .next()
            .is_some_and(|c| !(c.is_ascii_alphabetic() || c == '_'))
        {
            b.insert(0, '_');
        }
        if b.is_empty() {
            b = "layer".into();
        }
        let (mut o, mut i) = (b.clone(), 2);
        while ids.contains(&o) {
            o = format!("{b}_{i}");
            i += 1;
        }
        ids.push(o.clone());
        o
    };
    fn lay(
        p: &Project,
        ci: usize,
        l: &L,
        w: i64,
        h: i64,
        lid: &mut dyn FnMut(&str) -> String,
    ) -> String {
        let (n, body) = match l {
            L::Folder(n, kids) => (
                n,
                kids.iter()
                    .rev()
                    .map(|k| lay(p, ci, k, w, h, lid))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            L::Leaf(n, k, wi) => {
                let png = draw(p, ci, k, *wi).encode_png().unwrap_or_default();
                (
                    n,
                    format!(
                        r#"<image x="0" y="0" width="{w}" height="{h}" href="data:image/png;base64,{}"/>"#,
                        base64::engine::general_purpose::STANDARD.encode(png)
                    ),
                )
            }
        };
        format!("<g id=\"{}\" inkscape:groupmode=\"layer\" inkscape:label=\"{}\" data-name=\"{}\">\n{body}\n</g>", lid(n), x(n), x(n))
    }
    let tree = lyr_tree(p, ci, keys, grp);
    let body: Vec<String> = tree
        .iter()
        .rev()
        .map(|l| lay(p, ci, l, w, h, &mut lid))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n<title>TileSmith pixel map</title>\n{}\n</svg>\n",
        body.join("\n")
    )
    .into_bytes()
}

/// PackBits, as Photoshop reads it
fn pack(src: &[u8], out: &mut Vec<u8>) {
    let n = src.len();
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j < n - 1 && j - i < 127 && src[j] == src[j + 1] {
            j += 1;
        }
        if j > i {
            out.push((-((j - i) as i32) & 255) as u8);
            out.push(src[i]);
            i = j + 1;
            continue;
        }
        j = i;
        while j < n && j - i < 128 && !(j < n - 1 && src[j] == src[j + 1]) {
            j += 1;
        }
        out.push((j - i - 1) as u8);
        out.extend_from_slice(&src[i..j]);
        i = j;
    }
}

/// psdRle(): one channel, row by row (row byte counts first, then the rows)
fn rle(pl: &[u8], w: usize, h: usize) -> Vec<u8> {
    let rows: Vec<Vec<u8>> = (0..h)
        .map(|y| {
            let mut r = vec![];
            pack(&pl[y * w..(y + 1) * w], &mut r);
            r
        })
        .collect();
    let mut o = vec![0, 1];
    for r in &rows {
        o.extend((r.len() as u16).to_be_bytes());
    }
    for r in rows {
        o.extend(r);
    }
    o
}

/// lyrPSD(): a Photoshop file: a layer per leaf cropped to what it draws, folders as group dividers, and the merged
/// picture
pub fn lyr_psd(p: &Project, ci: usize, keys: &[&'static str], grp: &str) -> Vec<u8> {
    let c = &p.cvs[ci];
    let (w, h) = (c.cw.max(1) as usize, c.ch.max(1) as usize);
    let mut comp = Pixmap::new(w as u32, h as u32).unwrap();
    // records: name, folder section (0 none, 1 open folder, 3 divider), picture
    let mut recs: Vec<(String, u32, Option<Pixmap>)> = vec![];
    fn walk(
        p: &Project,
        ci: usize,
        ls: &[L],
        comp: &mut Pixmap,
        recs: &mut Vec<(String, u32, Option<Pixmap>)>,
    ) {
        for l in ls.iter().rev() {
            match l {
                L::Folder(n, kids) => {
                    recs.push(("</Layer group>".into(), 3, None));
                    walk(p, ci, kids, comp, recs);
                    recs.push((n.clone(), 1, None));
                }
                L::Leaf(n, k, wi) => {
                    let pm = draw(p, ci, k, *wi);
                    comp.draw_pixmap(
                        0,
                        0,
                        pm.as_ref(),
                        &PixmapPaint::default(),
                        Transform::identity(),
                        None,
                    );
                    recs.push((n.clone(), 0, Some(pm)));
                }
            }
        }
    }
    walk(p, ci, &lyr_tree(p, ci, keys, grp), &mut comp, &mut recs);
    let (mut rb, mut cb): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    for (name, sec, pm) in &recs {
        let (mut t, mut lf, mut bo, mut ri) = (0u32, 0u32, 0u32, 0u32);
        let mut ch: Option<Vec<(i16, Vec<u8>)>> = None;
        if let Some(pm) = pm {
            let px = pm.pixels();
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1i64, -1i64);
            for y in 0..h {
                let (mut a, mut b) = (-1i64, -1i64);
                for xx in 0..w {
                    if px[y * w + xx].alpha() != 0 {
                        if a < 0 {
                            a = xx as i64;
                        }
                        b = xx as i64;
                    }
                }
                if a >= 0 {
                    x0 = x0.min(a as usize);
                    x1 = x1.max(b);
                    y0 = y0.min(y);
                    y1 = y as i64;
                }
            }
            if x1 >= 0 {
                (t, lf, bo, ri) = (y0 as u32, x0 as u32, y1 as u32 + 1, x1 as u32 + 1);
                let (cw, chh) = ((ri - lf) as usize, (bo - t) as usize);
                let mut pl = [
                    vec![0u8; cw * chh],
                    vec![0u8; cw * chh],
                    vec![0u8; cw * chh],
                    vec![0u8; cw * chh],
                ];
                for y in 0..chh {
                    for xx in 0..cw {
                        let q = px[(y + t as usize) * w + xx + lf as usize].demultiply();
                        let i = y * cw + xx;
                        pl[0][i] = q.red();
                        pl[1][i] = q.green();
                        pl[2][i] = q.blue();
                        pl[3][i] = q.alpha();
                    }
                }
                ch = Some(vec![
                    (-1, rle(&pl[3], cw, chh)),
                    (0, rle(&pl[0], cw, chh)),
                    (1, rle(&pl[1], cw, chh)),
                    (2, rle(&pl[2], cw, chh)),
                ]);
            }
        }
        let ch = ch.unwrap_or_else(|| [-1, 0, 1, 2].map(|i| (i, vec![0u8, 0])).to_vec());
        // names: a Pascal string in plain ASCII, and the full name in Unicode
        let nm: String = name.chars().take(200).collect();
        let asc: String = nm
            .chars()
            .map(|c| if (' '..='~').contains(&c) { c } else { fold(c) })
            .collect();
        let mut ex: Vec<u8> = vec![0; 8];
        ex.push(asc.len() as u8);
        ex.extend(asc.bytes());
        let mut q = 1 + asc.len();
        while q % 4 != 0 {
            ex.push(0);
            q += 1;
        }
        let u: Vec<u16> = nm.encode_utf16().collect();
        let mut uni: Vec<u8> = (u.len() as u32).to_be_bytes().to_vec();
        for c in &u {
            uni.extend(c.to_be_bytes());
        }
        if u.len() % 2 == 1 {
            uni.extend([0, 0]);
        }
        ex.extend(b"8BIMluni");
        ex.extend((uni.len() as u32).to_be_bytes());
        ex.extend(&uni);
        if *sec != 0 {
            ex.extend(b"8BIMlsct");
            ex.extend(4u32.to_be_bytes());
            ex.extend(sec.to_be_bytes());
        }
        for v in [t, lf, bo, ri] {
            rb.extend(v.to_be_bytes());
        }
        rb.extend(4u16.to_be_bytes());
        for (i, b) in &ch {
            rb.extend((*i as u16).to_be_bytes());
            rb.extend((b.len() as u32).to_be_bytes());
        }
        rb.extend(b"8BIMnorm");
        rb.extend([255, 0, 0, 0]);
        rb.extend((ex.len() as u32).to_be_bytes());
        rb.extend(ex);
        for (_, b) in ch {
            cb.extend(b);
        }
    }
    let mut li: Vec<u8> = (recs.len() as u16).to_be_bytes().to_vec();
    li.extend(rb);
    li.extend(cb);
    if li.len() % 2 == 1 {
        li.push(0);
    }
    let mut lmi: Vec<u8> = (li.len() as u32).to_be_bytes().to_vec();
    lmi.extend(li);
    lmi.extend(0u32.to_be_bytes());
    let mut o: Vec<u8> = b"8BPS".to_vec();
    o.extend(1u16.to_be_bytes());
    o.extend([0; 6]);
    o.extend(3u16.to_be_bytes());
    o.extend((h as u32).to_be_bytes());
    o.extend((w as u32).to_be_bytes());
    o.extend(8u16.to_be_bytes());
    o.extend(3u16.to_be_bytes());
    o.extend(0u32.to_be_bytes());
    o.extend(0u32.to_be_bytes());
    o.extend((lmi.len() as u32).to_be_bytes());
    o.extend(lmi);
    // the merged picture: RGB from the composite (no alpha, so empty areas are black)
    o.extend(1u16.to_be_bytes());
    let cpx = comp.pixels();
    let mut rows: Vec<Vec<u8>> = vec![];
    for k in 0..3 {
        let plane: Vec<u8> = cpx
            .iter()
            .map(|q| {
                let d = q.demultiply();
                [d.red(), d.green(), d.blue()][k]
            })
            .collect();
        for y in 0..h {
            let mut r = vec![];
            pack(&plane[y * w..(y + 1) * w], &mut r);
            rows.push(r);
        }
    }
    for r in &rows {
        o.extend((r.len() as u16).to_be_bytes());
    }
    for r in rows {
        o.extend(r);
    }
    o
}

/// a letter with its accent removed, or ? (the ASCII layer name)
fn fold(c: char) -> char {
    const A: [(&str, char); 12] = [
        ("àáâãäå", 'a'),
        ("ÀÁÂÃÄÅ", 'A'),
        ("èéêë", 'e'),
        ("ÈÉÊË", 'E'),
        ("ìíîï", 'i'),
        ("ÌÍÎÏ", 'I'),
        ("òóôõö", 'o'),
        ("ÒÓÔÕÖ", 'O'),
        ("ùúûü", 'u'),
        ("ÙÚÛÜ", 'U'),
        ("ñ", 'n'),
        ("ç", 'c'),
    ];
    A.iter()
        .find(|(s, _)| s.contains(c))
        .map(|x| x.1)
        .unwrap_or('?')
}

/// the chosen layers (available ones not switched off in S.lyrOff), in LYRS order
pub fn lyr_keys(p: &Project) -> Vec<&'static str> {
    let off: Vec<String> =
        p.s.get("lyrOff")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
    lyr_avail(p)
        .into_iter()
        .filter(|k| !off.iter().any(|o| o == k))
        .collect()
}

/// the file name for canvas ci
pub fn lyr_name_file(p: &Project, ci: usize, fmt: &str) -> String {
    format!(
        "tilesmith-layers{}.{fmt}",
        tilesmith_core::export::cv_tag(p, ci)
    )
}
