//! Export processor config (EXPERIMENTAL in today's app): per canvas a wiring sheet (CSV and JSON) and, for NovaStar
//! processors, a NovaLCT screen connection file (.scr), plus the receiving card files the walls use, bundled in a
//! stored .zip. The .scr layout follows the open-source decoder in sarakusha/novastar (MIT, read from NovaLCT): "DSCI"
//! header, DVI info, screen info (Standard screens of cabinet regions: sending card, port, order on the cable,
//! position, size) and screen adjust info, each with a 16-bit byte-sum checksum.
use crate::catalog::tables;
use crate::eng::{pieces, W};
use crate::export::cv_tag;
use crate::info::{js, red_plan};
use crate::project::Project;
use crate::wiring::{port_plan, proc_on};
use serde_json::{json, Map, Value};

/// cfgNova(): the processor is a NovaStar one
pub fn cfg_nova(p: &Project) -> bool {
    brand(p).as_deref() == Some("NovaStar")
}

fn brand(p: &Project) -> Option<String> {
    tables()
        .get("PROC")
        .get(p.s.get("proc").and_then(|v| v.as_str()).unwrap_or(""))
        .and_then(|m| m.get("brand"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

/// SB(n): a tiny little-endian binary writer over an n-byte buffer
struct Sb(Vec<u8>);
impl Sb {
    fn new(n: usize) -> Sb {
        Sb(vec![0; n])
    }
    fn u8(&mut self, o: usize, x: i64) {
        self.0[o] = (x & 255) as u8;
    }
    fn u16(&mut self, o: usize, x: i64) {
        self.0[o..o + 2].copy_from_slice(&((x & 65535) as u16).to_le_bytes());
    }
    fn u32(&mut self, o: usize, x: i64) {
        self.0[o..o + 4].copy_from_slice(&(x as u32).to_le_bytes());
    }
    fn str(&mut self, o: usize, t: &str, n: usize) {
        for (i, c) in t.encode_utf16().take(n).enumerate() {
            self.0[o + i] = (c & 127) as u8;
        }
    }
    fn sum(&self, a: usize, e: Option<usize>) -> i64 {
        let e = e.unwrap_or(self.0.len());
        self.0[a..e]
            .iter()
            .fold(0i64, |x, b| (x + *b as i64) & 65535)
    }
}

pub struct Region {
    pub s: i64,
    pub p: i64,
    pub ci: i64,
    pub x: i64,
    pub y: i64,
    pub xi: i64,
    pub yi: i64,
    pub w: i64,
    pub h: i64,
}
pub struct Screen {
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub cols: i64,
    pub rows: i64,
    pub regions: Vec<Region>,
}

/// scrBytes(): the NovaLCT screen connection file
pub fn scr_bytes(cw: i64, ch: i64, screens: &[Screen]) -> Vec<u8> {
    let mut d = Sb::new(128);
    d.u16(0, 1001);
    d.u8(4, 1);
    d.u8(5, 1);
    d.u16(6, cw);
    d.u16(8, ch);
    let s = d.sum(4, None);
    d.u16(2, s);
    let ext = format!(
        "[{}]",
        (0..screens.len())
            .map(|i| format!(
                r#"{{"si":{i},"x1":0,"y1":0,"x2":0,"y2":0,"x3":0,"y3":0,"x4":0,"y4":0}}"#
            ))
            .collect::<Vec<_>>()
            .join(",")
    );
    let ext = ext.as_bytes();
    let lens: Vec<usize> = screens.iter().map(|s| 10 + 17 * s.regions.len()).collect();
    let hd = 133 + 4 * screens.len();
    let ext_pos = hd + lens.iter().sum::<usize>();
    let mut si = Sb::new(ext_pos + 2 + ext.len());
    si.u16(0, 1006);
    si.u32(28, ext_pos as i64);
    si.u8(132, screens.len() as i64);
    for (i, l) in lens.iter().enumerate() {
        si.u32(133 + 4 * i, *l as i64);
    }
    let mut o = hd;
    for s in screens {
        si.u8(o, 1);
        si.u8(o + 1, 0);
        si.u16(o + 2, s.x);
        si.u16(o + 4, s.y);
        si.u16(o + 6, s.cols);
        si.u16(o + 8, s.rows);
        o += 10;
        for r in &s.regions {
            si.u8(o, r.s);
            si.u8(o + 1, r.p);
            si.u16(o + 2, r.ci);
            si.u16(o + 4, r.x);
            si.u16(o + 6, r.y);
            si.u16(o + 8, r.xi);
            si.u16(o + 10, r.yi);
            si.u16(o + 12, r.w);
            si.u16(o + 14, r.h);
            si.u8(o + 16, 255);
            o += 17;
        }
    }
    si.u16(o, ext.len() as i64);
    si.0[o + 2..o + 2 + ext.len()].copy_from_slice(ext);
    let s = si.sum(4, None);
    si.u16(2, s);
    let mut a = Sb::new(133 + 40 * screens.len());
    a.u16(0, 1002);
    a.u8(132, screens.len() as i64);
    for (i, s) in screens.iter().enumerate() {
        let q = 133 + 40 * i;
        a.u8(q, 0);
        a.u8(q + 1, 1);
        a.u8(q + 2, 0);
        a.u8(q + 3, 1);
        a.u8(q + 4, 0xe4);
        let nm: String = s.name.chars().filter(|c| (' '..='~').contains(c)).collect();
        a.str(q + 5, &nm, 19);
    }
    let s = a.sum(4, None);
    a.u16(2, s);
    let mut h = Sb::new(54 + 128 + si.0.len() + a.0.len());
    h.str(0, "DSCI", 4);
    h.u32(6, 128);
    h.u32(10, si.0.len() as i64);
    h.u16(14, a.0.len() as i64);
    h.0[54..54 + 128].copy_from_slice(&d.0);
    h.0[182..182 + si.0.len()].copy_from_slice(&si.0);
    let n = 182 + si.0.len();
    h.0[n..n + a.0.len()].copy_from_slice(&a.0);
    let s = h.sum(6, Some(n));
    h.u16(4, s);
    h.0
}

/// one wired tile (cfgRows)
pub struct Row {
    pub port: usize,
    pub sender: usize,
    pub port_on_sender: usize,
    pub order: usize,
    pub wall: String,
    pub wi: usize,
    pub tile: usize,
    pub col: i64,
    pub row: i64,
    pub x: f64,
    pub y: f64,
    pub w: i64,
    pub h: i64,
    pub half: bool,
    pub model: String,
}

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}
fn wall_name(m: &Map<String, Value>, i: usize) -> String {
    match m.get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("Wall {}", i + 1),
    }
}

/// cfgRows(): every wired tile of a canvas: port, sending card, place on the cable, position
pub fn cfg_rows(p: &Project, ci: usize) -> Vec<Row> {
    let walls = &p.cvs[ci].walls;
    let plan = port_plan(&p.s, walls);
    let pp = (nf(&p.s, "pports") as i64).max(1) as usize;
    let mut rows = vec![];
    for (wi, m) in walls.iter().enumerate() {
        let q = pieces(&W::of(m));
        for port in plan.get(wi).map(|v| v.as_slice()).unwrap_or(&[]) {
            for (ci, e) in port.tiles.iter().enumerate() {
                let Some(r) = q.of(*e) else { continue };
                rows.push(Row {
                    port: port.p,
                    sender: (port.p - 1) / pp + 1,
                    port_on_sender: (port.p - 1) % pp + 1,
                    order: ci + 1,
                    wall: wall_name(m, wi),
                    wi,
                    tile: r.id,
                    col: if q.lay { r.u } else { r.c },
                    row: if q.lay { r.v } else { r.r },
                    x: nf(m, "ox") + r.x as f64,
                    y: nf(m, "oy") + r.y as f64,
                    w: r.w,
                    h: r.h,
                    half: r.half,
                    model: m
                        .get("preset")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });
            }
        }
    }
    rows
}

/// cfgScreens(): one screen per wired wall
pub fn cfg_screens(p: &Project, ci: usize, rows: &[Row]) -> Vec<Screen> {
    p.cvs[ci]
        .walls
        .iter()
        .enumerate()
        .map(|(wi, m)| {
            let mut r: Vec<&Row> = rows.iter().filter(|r| r.wi == wi).collect();
            r.sort_by(|a, b| a.col.cmp(&b.col).then(a.row.cmp(&b.row)));
            let q = pieces(&W::of(m));
            let (cols, rws) = match (&q.g, q.lay) {
                (Some(g), true) => (g.uc, g.ur),
                _ => (nf(m, "cols") as i64, nf(m, "rows") as i64),
            };
            Screen {
                name: wall_name(m, wi),
                x: nf(m, "ox").max(0.0) as i64,
                y: nf(m, "oy").max(0.0) as i64,
                cols,
                rows: rws,
                regions: r
                    .iter()
                    .map(|r| Region {
                        s: r.sender as i64 - 1,
                        p: r.port_on_sender as i64 - 1,
                        ci: r.order as i64 - 1,
                        x: r.x.max(0.0) as i64,
                        y: r.y.max(0.0) as i64,
                        xi: r.col,
                        yi: r.row,
                        w: r.w,
                        h: r.h,
                    })
                    .collect(),
            }
        })
        .filter(|s| !s.regions.is_empty())
        .collect()
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for x in b {
        c ^= *x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    c ^ 0xffff_ffff
}

/// zipStore(): a .zip without compression; `dt` is (DOS date, DOS time)
pub fn zip_store(files: &[(String, Vec<u8>)], dt: (u16, u16)) -> Vec<u8> {
    let (date, tm) = (dt.0 as i64, dt.1 as i64);
    let (mut out, mut cen) = (vec![], vec![]);
    let mut off = 0usize;
    for (name, data) in files {
        let nm = name.as_bytes();
        let c = crc32(data) as i64;
        let mut l = Sb::new(30 + nm.len());
        l.u32(0, 0x0403_4b50);
        l.u16(4, 20);
        l.u16(10, tm);
        l.u16(12, date);
        l.u32(14, c);
        l.u32(18, data.len() as i64);
        l.u32(22, data.len() as i64);
        l.u16(26, nm.len() as i64);
        l.0[30..].copy_from_slice(nm);
        let mut ce = Sb::new(46 + nm.len());
        ce.u32(0, 0x0201_4b50);
        ce.u16(4, 20);
        ce.u16(6, 20);
        ce.u16(12, tm);
        ce.u16(14, date);
        ce.u32(16, c);
        ce.u32(20, data.len() as i64);
        ce.u32(24, data.len() as i64);
        ce.u16(28, nm.len() as i64);
        ce.u32(42, off as i64);
        ce.0[46..].copy_from_slice(nm);
        off += l.0.len() + data.len();
        out.extend_from_slice(&l.0);
        out.extend_from_slice(data);
        cen.extend_from_slice(&ce.0);
    }
    let mut e = Sb::new(22);
    e.u32(0, 0x0605_4b50);
    e.u16(8, files.len() as i64);
    e.u16(10, files.len() as i64);
    e.u32(12, cen.len() as i64);
    e.u32(16, off as i64);
    out.extend_from_slice(&cen);
    out.extend_from_slice(&e.0);
    out
}

fn csv_cell(v: &str) -> String {
    if v.contains(['"', ',', '\n']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// whole floats as integers, like JSON.stringify
fn norm(v: Value) -> Value {
    match v {
        Value::Number(n) if !n.is_i64() && !n.is_u64() => {
            crate::project::num(n.as_f64().unwrap_or(0.0))
        }
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, norm(v))).collect()),
        v => v,
    }
}

/// JSON.stringify(v, null, 1)
fn json1(v: &Value) -> String {
    use serde::Serialize;
    let mut b = vec![];
    let f = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut s = serde_json::Serializer::with_formatter(&mut b, f);
    v.serialize(&mut s).ok();
    String::from_utf8(b).unwrap_or_default()
}

pub struct Cfg {
    pub files: Vec<(String, Vec<u8>)>,
    pub name: String,
    pub sum: Vec<String>,
}

/// exportConfig() without the saving: the files of the zip, its file name and the summary for the toast. Err is the
/// message today's app shows instead.
pub fn config_files(p: &Project) -> Result<Cfg, &'static str> {
    if !proc_on(&p.s) {
        return Err("Pick an LED processor first.");
    }
    let nova = cfg_nova(p);
    let (mut files, mut sum): (Vec<(String, Vec<u8>)>, Vec<String>) = (vec![], vec![]);
    let mut none = true;
    let pname =
        p.s.get("proc")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    for (ci, c) in p.cvs.iter().enumerate() {
        let rows = cfg_rows(p, ci);
        let tag = cv_tag(p, ci);
        if rows.is_empty() {
            continue;
        }
        none = false;
        let mut csv = vec!["Port,Sending card,Port on card,Order on cable,Wall,Tile,Column,Row,X px,Y px,Width px,Height px,Half tile,Tile model".to_string()];
        for r in &rows {
            let v = [
                r.port.to_string(),
                r.sender.to_string(),
                r.port_on_sender.to_string(),
                r.order.to_string(),
                r.wall.clone(),
                r.tile.to_string(),
                (r.col + 1).to_string(),
                (r.row + 1).to_string(),
                js(r.x),
                js(r.y),
                r.w.to_string(),
                r.h.to_string(),
                if r.half { "yes" } else { "no" }.to_string(),
                r.model.clone(),
            ];
            csv.push(v.iter().map(|x| csv_cell(x)).collect::<Vec<_>>().join(","));
        }
        files.push((format!("wiring{tag}.csv"), csv.join("\r\n").into_bytes()));
        let plan = port_plan(&p.s, &c.walls);
        let rp = red_plan(&p.s, &c.walls, &plan);
        let g = |m: &Map<String, Value>, k: &str| m.get(k).cloned().unwrap_or(Value::Null);
        let mut ret = vec![];
        for (i, m) in c.walls.iter().enumerate() {
            let mut o = Map::new();
            if let Some(n) = m.get("name") {
                o.insert("wall".into(), n.clone());
            }
            o.insert(
                "redundancy".into(),
                rp.got.get(i).map(|s| json!(s)).unwrap_or(Value::Null),
            );
            ret.push(Value::Object(o));
        }
        let walls: Vec<Value> = c
            .walls
            .iter()
            .map(|m| {
                let mut o = Map::new();
                for (k, f) in [
                    ("name", "name"),
                    ("x", "ox"),
                    ("y", "oy"),
                    ("cols", "cols"),
                    ("rows", "rows"),
                ] {
                    if let Some(v) = m.get(f) {
                        o.insert(k.into(), v.clone());
                    }
                }
                let mut t = Map::new();
                if let Some(v) = m.get("preset") {
                    t.insert("model".into(), v.clone());
                }
                t.insert("px".into(), json!([g(m, "tw"), g(m, "th")]));
                t.insert("mm".into(), json!([g(m, "wmm"), g(m, "hmm"), g(m, "dmm")]));
                if let Some(v) = m.get("pitch") {
                    t.insert("pitch".into(), v.clone());
                }
                o.insert("tile".into(), Value::Object(t));
                Value::Object(o)
            })
            .collect();
        let tiles: Vec<Value> = rows
            .iter()
            .map(|r| {
                json!({"port": r.port, "sender": r.sender, "portOnSender": r.port_on_sender, "order": r.order, "wall": r.wall, "wi": r.wi, "tile": r.tile,
                    "col": r.col, "row": r.row, "x": crate::project::num(r.x), "y": crate::project::num(r.y), "w": r.w, "h": r.h, "half": r.half, "model": r.model})
            })
            .collect();
        let j = json!({"app": "TileSmith", "experimental": true, "canvas": {"name": c.name, "width": c.cw, "height": c.ch}, "processor": pname,
            "pixelsPerPort": g(&p.s, "ppx"), "portsPerCard": g(&p.s, "pports"), "returnPorts": ret, "walls": walls, "tiles": tiles});
        files.push((format!("wiring{tag}.json"), json1(&norm(j)).into_bytes()));
        if nova {
            let sc = cfg_screens(p, ci, &rows);
            let big = sc
                .iter()
                .any(|s| s.regions.iter().any(|r| r.s > 255 || r.p > 255));
            if !big && sc.len() <= 255 {
                files.push((
                    format!("novastar-screen{tag}.scr"),
                    scr_bytes(c.cw, c.ch, &sc),
                ));
                sum.push(format!(
                    "{}: {} screen{}, {} cabinets",
                    c.name,
                    sc.len(),
                    if sc.len() == 1 { "" } else { "s" },
                    rows.len()
                ));
            }
        }
    }
    // receiving card files the walls use (carried in the project file)
    let rc = p
        .keep
        .get("rc")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let mut used: Vec<(String, Vec<String>)> = vec![];
    for c in &p.cvs {
        for w in &c.walls {
            let id = w.get("rcfg").and_then(|v| v.as_str()).unwrap_or("");
            if id.is_empty()
                || !rc
                    .get(id)
                    .is_some_and(|x| x.get("data").is_some_and(|d| d.is_string()))
            {
                continue;
            }
            let wn = w
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("wall");
            let s = format!(
                "{}{} ({})",
                if p.cvs.len() > 1 {
                    format!("{} / ", c.name)
                } else {
                    String::new()
                },
                wn,
                w.get("preset").and_then(|v| v.as_str()).unwrap_or("")
            );
            match used.iter_mut().find(|u| u.0 == id) {
                Some(u) => u.1.push(s),
                None => used.push((id.to_string(), vec![s])),
            }
        }
    }
    let mut seen: Vec<String> = vec![];
    let mut readme = vec![
        "NovaStar receiving card files used in this project".to_string(),
        String::new(),
    ];
    let mut n_used = 0;
    for (id, ws) in &used {
        let r = &rc[id];
        let Some(data) = r
            .get("data")
            .and_then(|v| v.as_str())
            .and_then(crate::rc::b64d)
        else {
            continue;
        };
        n_used += 1;
        let ext = if r.get("ext").and_then(|v| v.as_str()) == Some("rcfg") {
            "rcfg"
        } else {
            "rcfgx"
        };
        let rname: String = r
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or(format!("receiving-card.{ext}"))
            .chars()
            .take(120)
            .collect();
        let mut nm = format!("receiving-card-files/{rname}");
        while seen.contains(&nm) {
            let suf = format!("-{}", id.chars().take(6).collect::<String>());
            let low = nm.to_ascii_lowercase();
            let cut = if low.ends_with(".rcfgx") {
                nm.len() - 6
            } else if low.ends_with(".rcfg") {
                nm.len() - 5
            } else {
                nm.len()
            };
            nm = format!("{}{suf}{}", &nm[..cut], &nm[cut..]);
        }
        seen.push(nm.clone());
        files.push((nm, data));
        sum.push(format!("{rname}: {}", ws.join(", ")));
        let s = |k: &str, n: usize| {
            r.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(n)
                .collect::<String>()
        };
        let (vd, rv) = (s("vendor", 60), s("revision", 40));
        readme.push(format!(
            "{rname}{}{}\r\n  used on: {}",
            if vd.is_empty() {
                String::new()
            } else {
                format!(" | vendor/source: {vd}")
            },
            if rv.is_empty() {
                String::new()
            } else {
                format!(" | revision: {rv}")
            },
            ws.join(", ")
        ));
    }
    if n_used > 0 {
        none = false;
        readme.push(String::new());
        readme.push("Send them to the receiving cards in NovaLCT (Screen Configuration > Receiving Card > Load from File, then Send and Save) only on cabinets that match the file.".into());
        files.push((
            "receiving-card-files/README.txt".into(),
            readme.join("\r\n").into_bytes(),
        ));
    }
    if none {
        return Err("Wire some data first (Data wiring), then download the config file.");
    }
    let rd = [
        "TileSmith processor config (EXPERIMENTAL)".to_string(),
        String::new(),
        format!("Processor: {pname}"),
        String::new(),
        if nova {
            "novastar-screen*.scr: NovaLCT screen connection file. In NovaLCT open Screen Configuration > Screen Connection, load the file (Load from File), compare the cabinet map with your cables, then Send to HW and Save. Each wall is one screen; each tile is a cabinet with its sending card, port and order on the cable. Return / backup ports are not included (set redundancy in NovaLCT). NovaStar COEX units managed in VMP (VX Pro, MX series) use VMP project files and may not accept .scr files."
        } else {
            "No loadable configuration file format is published for this processor, so only the wiring sheet is included."
        }
        .to_string(),
        String::new(),
        "wiring*.csv / wiring*.json: every wired tile with its port, sending card, order on the cable and pixel position on the canvas.".into(),
        String::new(),
        "Made by TileSmith. Verify everything on the processor before use.".into(),
    ];
    files.push(("README.txt".into(), rd.join("\r\n").into_bytes()));
    let name = format!(
        "tilesmith-{}{}.zip",
        if nova { "novastar-config" } else { "wiring" },
        if p.cvs.len() > 1 {
            String::new()
        } else {
            cv_tag(p, p.ac)
        }
    );
    Ok(Cfg { files, name, sum })
}

/// the button text and note under the LED processor settings (cfgBox)
pub fn cfg_text(p: &Project) -> (&'static str, String) {
    if cfg_nova(p) {
        ("Download config file\n(NovaStar .scr + wiring sheet)", "Makes a NovaLCT screen connection file (.scr) for each canvas: every tile's position, size, sending card, port and order on the cable. Load it in NovaLCT: Screen Configuration › Screen Connection › Load from File, check it against the cables, then Send to HW and Save. VX Pro and MX series managed in VMP use their own project files and may not accept it. Also includes a wiring sheet (CSV and JSON).".into())
    } else {
        let b = brand(p).unwrap_or("This processor".into());
        ("Download wiring sheet", format!("{b} has no published file format that can be loaded, so this downloads a wiring sheet (CSV and JSON) with every tile's port, cable order and position to enter by hand."))
    }
}
