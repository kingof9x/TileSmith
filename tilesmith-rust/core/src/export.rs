//! Files made from a project for other programs (the exports in today's app's top bar).
use crate::eng::{pieces, W};
use crate::info::js;
use crate::project::Project;

/// esc(): text safe inside XML/HTML
pub fn esc(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// cvTag(): "-<canvas name>" for file names when the project has more than one canvas
pub fn cv_tag(p: &Project, ci: usize) -> String {
    if p.cvs.len() < 2 {
        return String::new();
    }
    // /[^\w-]+/g → '_' (ASCII word characters, like JavaScript)
    let mut o = String::new();
    let mut run = false;
    for c in p.cvs[ci].name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            o.push(c);
            run = false;
        } else if !run {
            o.push('_');
            run = true;
        }
    }
    let o = o.trim_matches('_');
    format!("-{}", o.chars().take(30).collect::<String>())
}

/// outName(): an output name, with the canvas name after it for canvases past the first
pub fn out_name(p: &Project, base: &str, ci: usize) -> String {
    if ci > 0 && ci < p.cvs.len() {
        format!("{base} - {}", p.cvs[ci].name)
    } else {
        base.to_string()
    }
}

fn f4(v: f64) -> String {
    js((v * 1e4).round() / 1e4)
}

/// resolumeXML(): a Resolume Arena Advanced Output preset for canvas `ci` (XmlState > ScreenSetup > Screen > Slice):
/// composition = canvas, one virtual output the size of the canvas, one slice per wall or per tile. `id` numbers the
/// slices (today's app starts from the clock).
pub fn resolume_xml(p: &Project, ci: usize, per_tile: bool, mut id: u64) -> String {
    let cv = &p.cvs[ci];
    let pr =
        |n: &str, t: &str, v: &str| format!(r#"<Param name="{n}" T="{t}" value="{}"/>"#, esc(v));
    let vx = |x: f64, y: f64, w: f64, h: f64| {
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
            .iter()
            .map(|(a, b)| format!(r#"<v x="{}" y="{}"/>"#, js(*a), js(*b)))
            .collect::<String>()
    };
    let mut rects: Vec<(String, f64, f64, f64, f64)> = vec![];
    for (i, m) in cv.walls.iter().enumerate() {
        let w = W::of(m);
        let nm = match m.get("name").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => format!("Wall {}", i + 1),
        };
        let ox = m.get("ox").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let oy = m.get("oy").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let pc = pieces(&w);
        if per_tile {
            let mut l: Vec<_> = pc.list.iter().collect();
            l.sort_by_key(|r| r.id);
            for r in l {
                rects.push((
                    format!("{nm} T{:02}{}", r.id, if r.half { " half" } else { "" }),
                    ox + r.x as f64,
                    oy + r.y as f64,
                    r.w as f64,
                    r.h as f64,
                ));
            }
        } else {
            rects.push((nm, ox, oy, pc.bw as f64, pc.bh as f64));
        }
    }
    let sl: Vec<String> = rects
        .iter()
        .map(|(n, x, y, w, h)| {
            let mut mesh = String::new();
            for j in 0..4 {
                for i in 0..4 {
                    mesh += &format!(r#"<v x="{}" y="{}"/>"#, f4(x + w * i as f64 / 3.0), f4(y + h * j as f64 / 3.0));
                }
            }
            let r = vx(*x, *y, *w, *h);
            let s = format!(
                r#"<Slice uniqueId="{id}"><Params name="Common">{}{}</Params><Params name="Input"><ParamChoice name="Input Source" default="0:1" value="0:1" storeChoices="0"/></Params><Params name="Output">{}</Params><InputRect orientation="0">{r}</InputRect><OutputRect orientation="0">{r}</OutputRect><Warper><Params name="Warper"><ParamChoice name="Point Mode" default="PM_LINEAR" value="PM_LINEAR" storeChoices="0"/>{}</Params><BezierWarper controlWidth="4" controlHeight="4"><vertices>{mesh}</vertices></BezierWarper><Homography><src>{r}</src><dst>{r}</dst></Homography></Warper></Slice>"#,
                pr("Name", "STRING", n),
                pr("Enabled", "BOOL", "1"),
                pr("Flip", "UINT8", "0"),
                pr("Flip", "UINT8", "0")
            );
            id += 1;
            s
        })
        .collect();
    let nm = format!("TileSmith{} {}x{}", cv_tag(p, ci), cv.cw, cv.ch);
    let base = match p.s.get("ndiName").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s,
        _ => "TileSmith",
    };
    let scr = out_name(p, base, ci);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<XmlState name=\"{}\">\n<versionInfo name=\"Resolume Arena\" majorVersion=\"7\" minorVersion=\"27\" microVersion=\"0\" revision=\"14395\"/>\n<ScreenSetup name=\"ScreenSetup\"><Params name=\"ScreenSetupParams\"/><CurrentCompositionTextureSize width=\"{cw}\" height=\"{ch}\"/><screens>\n<Screen name=\"{}\" uniqueId=\"{id}\"><Params name=\"Params\">{}{}{}</Params><layers>\n{}\n</layers><OutputDevice><OutputDeviceVirtual name=\"{}\" deviceId=\"VirtualTileSmith\" width=\"{cw}\" height=\"{ch}\"/></OutputDevice></Screen>\n</screens></ScreenSetup></XmlState>\n",
        esc(&nm),
        esc(&scr),
        pr("Name", "STRING", &scr),
        pr("Enabled", "BOOL", "1"),
        pr("Hidden", "BOOL", "0"),
        sl.join("\n"),
        esc(&nm),
        cw = cv.cw,
        ch = cv.ch
    )
}

/// the file name today's app gives canvas `ci`'s Resolume preset
pub fn resolume_name(p: &Project, ci: usize) -> String {
    let cv = &p.cvs[ci];
    format!("tilesmith{}-{}x{}.xml", cv_tag(p, ci), cv.cw, cv.ch)
}
