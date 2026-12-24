//! Settings kept as lists: Locations (S.zones, zSan / zAdd / zDel / zAct / zInput in today's app), the extra rigging
//! parts saved per tile model (S.rparts, rigParts / rigSet) and switching cable units (cUnitSwap).
use crate::catalog::tables;
use crate::project::{num, Project};
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: i64,
    pub name: String,
    pub c: String,
}

fn is_hex(t: &str) -> bool {
    t.len() == 7 && t.starts_with('#') && t[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn zcol() -> Vec<String> {
    tables()
        .get("ZCOL")
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn clean_name(t: &str) -> String {
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(30)
        .collect()
}

/// the locations as zSan leaves them: at most 20, unique ids above 0, a name and a colour each
pub fn zones(p: &Project) -> Vec<Zone> {
    let cols = zcol();
    let mut seen: Vec<i64> = vec![];
    let list =
        p.s.get("zones")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
    list.iter()
        .take(20)
        .enumerate()
        .map(|(i, z)| {
            let mut id = z
                .get("id")
                .and_then(|v| v.as_f64())
                .map(|f| f.round() as i64)
                .unwrap_or(0);
            if id <= 0 || seen.contains(&id) {
                id = 1;
            }
            while seen.contains(&id) {
                id += 1;
            }
            seen.push(id);
            let name = match z.get("name") {
                None | Some(Value::Null) => format!("Location {}", i + 1),
                Some(Value::String(s)) => clean_name(s),
                Some(v) => clean_name(&v.to_string()),
            };
            let c = z
                .get("c")
                .and_then(|v| v.as_str())
                .filter(|c| is_hex(c))
                .map(String::from)
                .unwrap_or_else(|| cols[i % cols.len()].clone());
            Zone {
                id,
                name: if name.is_empty() {
                    "Location".into()
                } else {
                    name
                },
                c,
            }
        })
        .collect()
}

fn put_zones(p: &mut Project, zs: &[Zone]) {
    p.s.insert(
        "zones".into(),
        Value::Array(
            zs.iter()
                .map(|z| json!({"id": z.id, "name": z.name, "c": z.c}))
                .collect(),
        ),
    );
}

/// zSan(): cleans the list and drops hidden ids, the processor's and distros' locations that no longer exist
pub fn zsan(p: &mut Project) {
    let zs = zones(p);
    let ids: Vec<i64> = zs.iter().map(|z| z.id).collect();
    put_zones(p, &zs);
    let hide: Vec<Value> =
        p.s.get("zHide")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|v| v.as_i64().is_some_and(|i| ids.contains(&i)))
            .collect();
    p.s.insert("zHide".into(), Value::Array(hide));
    if !ids.contains(&(p.get_f("zProc") as i64)) {
        p.s.insert("zProc".into(), json!(0));
    }
    if let Some(ds) = p.s.get_mut("dists").and_then(|v| v.as_array_mut()) {
        for d in ds.iter_mut().filter_map(|d| d.as_object_mut()) {
            if !d
                .get("zone")
                .and_then(|v| v.as_i64())
                .is_some_and(|i| ids.contains(&i))
            {
                d.insert("zone".into(), json!(0));
            }
        }
    }
}

pub fn hidden(p: &Project) -> Vec<i64> {
    p.s.get("zHide")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_i64()).collect())
        .unwrap_or_default()
}

/// the location a wall is in, or 0
pub fn zone_of(p: &Project, w: &Map<String, Value>) -> i64 {
    let id = w.get("zone").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
    if zones(p).iter().any(|z| z.id == id) {
        id
    } else {
        0
    }
}

/// zAct(): add, del, up, hide (toggle), showall
pub fn zact(p: &mut Project, a: &str, id: i64) {
    zsan(p);
    let mut zs = zones(p);
    match a {
        "add" => {
            let mut nid = 1;
            while zs.iter().any(|z| z.id == nid) {
                nid += 1;
            }
            let n = zs.len();
            let mut k = n + 1;
            while zs.iter().any(|z| z.name == format!("Location {k}")) {
                k += 1;
            }
            let cols = zcol();
            let c = cols
                .iter()
                .find(|c| !zs.iter().any(|z| &z.c == *c))
                .cloned()
                .unwrap_or_else(|| cols[n % cols.len()].clone());
            zs.push(Zone {
                id: nid,
                name: format!("Location {k}"),
                c,
            });
            put_zones(p, &zs);
        }
        "del" => {
            zs.retain(|z| z.id != id);
            put_zones(p, &zs);
            for c in p.cvs.iter_mut() {
                for w in c.walls.iter_mut() {
                    if w.get("zone").and_then(|v| v.as_f64()) == Some(id as f64) {
                        w.insert("zone".into(), json!(0));
                    }
                }
            }
            zsan(p);
        }
        "up" => {
            if let Some(i) = zs.iter().position(|z| z.id == id).filter(|i| *i > 0) {
                zs.swap(i - 1, i);
                put_zones(p, &zs);
            }
        }
        "hide" => {
            let mut h = hidden(p);
            if h.contains(&id) {
                h.retain(|x| *x != id);
            } else {
                h.push(id);
            }
            p.s.insert("zHide".into(), json!(h));
        }
        "showall" => {
            p.s.insert("zHide".into(), json!([]));
        }
        _ => {}
    }
}

/// zInput(): typing in the Locations panel. `what` is zn (name), zc (colour), zw (a wall, "ci:wi"), zg ("proc" or a
/// distro index).
pub fn zinput(p: &mut Project, what: &str, arg: &str, t: &str) {
    zsan(p);
    let v = t.trim().parse::<f64>().unwrap_or(0.0) as i64;
    match what {
        "zn" | "zc" => {
            let id: i64 = arg.parse().unwrap_or(0);
            let mut zs = zones(p);
            if let Some(z) = zs.iter_mut().find(|z| z.id == id) {
                if what == "zn" {
                    let n = clean_name(t);
                    z.name = if n.is_empty() { "Location".into() } else { n };
                } else if is_hex(t.trim()) {
                    z.c = t.trim().to_lowercase();
                }
            }
            put_zones(p, &zs);
        }
        "zw" => {
            if let Some((ci, wi)) = arg.split_once(':') {
                let (ci, wi) = (
                    ci.parse::<usize>().unwrap_or(usize::MAX),
                    wi.parse::<usize>().unwrap_or(usize::MAX),
                );
                if let Some(w) = p.cvs.get_mut(ci).and_then(|c| c.walls.get_mut(wi)) {
                    w.insert("zone".into(), json!(v));
                }
            }
        }
        "zg" if arg == "proc" => {
            p.s.insert("zProc".into(), json!(v));
        }
        "zg" => {
            let i: usize = arg.parse().unwrap_or(usize::MAX);
            if let Some(d) =
                p.s.get_mut("dists")
                    .and_then(|v| v.as_array_mut())
                    .and_then(|a| a.get_mut(i))
                    .and_then(|d| d.as_object_mut())
            {
                d.insert("zone".into(), json!(v));
            }
        }
        _ => {}
    }
}

// ---------- rigging parts

pub const RPER: [&str; 5] = ["tile", "column", "row", "wall", "hoist point"];

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub q: f64,
    pub per: String,
    pub kg: f64,
}

/// rigParts(model): the parts listed for that tile model, cleaned
pub fn rig_parts(p: &Project, model: &str) -> Vec<Part> {
    let a =
        p.s.get("rparts")
            .and_then(|v| v.as_object())
            .and_then(|o| o.get(model))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
    let n = |v: Option<&Value>| {
        v.and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
        .filter(|f| f.is_finite())
        .unwrap_or(0.0)
        .max(0.0)
    };
    a.iter()
        .filter_map(|r| r.as_array())
        .take(40)
        .map(|r| Part {
            name: match r.first() {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.chars().take(60).collect(),
                Some(v) => v.to_string().chars().take(60).collect(),
            },
            q: n(r.get(1)),
            per: r
                .get(2)
                .and_then(|v| v.as_str())
                .filter(|s| RPER.contains(s))
                .unwrap_or("tile")
                .to_string(),
            kg: n(r.get(3)),
        })
        .collect()
}

/// rigSet(model, list)
pub fn rig_set(p: &mut Project, model: &str, a: &[Part]) {
    if !p.s.get("rparts").is_some_and(|v| v.is_object()) {
        p.s.insert("rparts".into(), json!({}));
    }
    let o =
        p.s.get_mut("rparts")
            .and_then(|v| v.as_object_mut())
            .unwrap();
    if a.is_empty() {
        o.remove(model);
    } else {
        o.insert(
            model.into(),
            Value::Array(
                a.iter()
                    .map(|r| json!([r.name, num(r.q), r.per, num(r.kg)]))
                    .collect(),
            ),
        );
    }
}

/// a change to one field of one part (f: 0 name, 1 qty, 2 per, 3 kg), or "add" / "del"
pub fn rig_edit(p: &mut Project, op: &str, i: usize, f: usize, t: &str) {
    let model = p.get_s("preset");
    let mut a = rig_parts(p, &model);
    match op {
        "add" if a.len() < 40 => a.push(Part {
            name: "Part".into(),
            q: 1.0,
            per: "tile".into(),
            kg: 0.0,
        }),
        "del" if i < a.len() => {
            a.remove(i);
        }
        "set" if i < a.len() => {
            let r = &mut a[i];
            let n = t
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|f| f.is_finite())
                .unwrap_or(0.0)
                .max(0.0);
            match f {
                0 => r.name = t.chars().take(60).collect(),
                1 => r.q = n,
                2 => {
                    if RPER.contains(&t) {
                        r.per = t.into()
                    }
                }
                3 => r.kg = n,
                _ => {}
            }
        }
        _ => return,
    }
    rig_set(p, &model, &a);
}

// ---------- cable units

const FTM: f64 = 3.28084;
const CLDEF_M: [&str; 5] = [
    "1, 3, 5, 10, 15, 20, 30, 50",
    "1, 3, 5, 10, 15, 25",
    "90",
    "50, 100, 150, 300",
    "1, 3, 5, 10",
];
const CLDEF_FT: [&str; 5] = [
    "3, 10, 15, 25, 50, 75, 100, 150",
    "5, 10, 25, 50, 75, 100",
    "295",
    "150, 300, 500, 1000",
    "3, 10, 15, 30",
];

/// cLens(): a typed list of lengths as sorted unique positive numbers (at most 30)
pub fn c_lens(t: &str) -> Vec<f64> {
    let mut v: Vec<f64> = t
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .filter(|x| *x > 0.0 && *x < 1e5)
        .collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v.truncate(30);
    v
}

fn js_num(f: f64) -> String {
    crate::info::js(f)
}

/// cUnitSwap(a, b): changing between metres and feet converts every wall's distances and the owned lengths (a default
/// list becomes the other unit's default)
pub fn cunit_swap(p: &mut Project, a: &str, b: &str) {
    if a == b {
        return;
    }
    let f = if b == "ft" { FTM } else { 1.0 / FTM };
    let cv = |t: &str| {
        c_lens(t)
            .iter()
            .map(|x| js_num((x * f * 2.0).round() / 2.0))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for c in p.cvs.iter_mut() {
        for w in c.walls.iter_mut() {
            for k in ["cdD", "cdP"] {
                let v = w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
                w.insert(k.into(), num((v * f * 10.0).round() / 10.0));
            }
        }
    }
    let (d, e) = if a == "ft" {
        (CLDEF_FT, CLDEF_M)
    } else {
        (CLDEF_M, CLDEF_FT)
    };
    for (i, k) in [(0, "clenD"), (1, "clenP"), (3, "fibLen"), (4, "fibTail")] {
        let cur = p.get_s(k);
        let nv = if cur == d[i] {
            e[i].to_string()
        } else {
            cv(&cur)
        };
        p.s.insert(k.into(), json!(nv));
    }
    let lim = p.get_f("fibLim");
    let nl = if js_num(lim) == d[2] {
        e[2].parse::<f64>().unwrap()
    } else {
        (lim * f).round().max(1.0)
    };
    p.s.insert("fibLim".into(), num(nl));
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn zones_and_parts() {
        let mut p = Project::default();
        zact(&mut p, "add", 0);
        zact(&mut p, "add", 0);
        let z = zones(&p);
        assert_eq!(
            z.iter()
                .map(|z| (z.id, z.name.as_str()))
                .collect::<Vec<_>>(),
            vec![(1, "Location 1"), (2, "Location 2")]
        );
        assert_ne!(z[0].c, z[1].c);
        zinput(&mut p, "zw", "0:0", "2");
        assert_eq!(zone_of(&p, p.wall()), 2);
        zact(&mut p, "up", 2);
        assert_eq!(zones(&p)[0].id, 2);
        zact(&mut p, "del", 2);
        assert_eq!(zone_of(&p, p.wall()), 0);
        rig_edit(&mut p, "add", 0, 0, "");
        rig_edit(&mut p, "set", 0, 1, "2.5");
        rig_edit(&mut p, "set", 0, 2, "column");
        let m = p.get_s("preset");
        assert_eq!(
            rig_parts(&p, &m),
            vec![Part {
                name: "Part".into(),
                q: 2.5,
                per: "column".into(),
                kg: 0.0
            }]
        );
        rig_edit(&mut p, "del", 0, 0, "");
        assert!(rig_parts(&p, &m).is_empty());
        let d = p.get_s("clenD");
        cunit_swap(&mut p, "m", "ft");
        assert_eq!(p.get_s("clenP"), CLDEF_FT[1]);
        assert_eq!(p.get_f("fibLim"), 295.0);
        cunit_swap(&mut p, "ft", "m");
        assert_eq!(p.get_s("clenD"), d);
    }
}
