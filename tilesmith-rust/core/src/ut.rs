//! Your own tile models (Custom brand): kept on this computer and copied into every saved project that uses them
//! (`ut`: name → [width mm, height mm, px W, px H, pitch, kg, max W, depth mm], the order of the catalogue P).
use crate::catalog::tables;
use crate::project::{num, Project};
use serde_json::{json, Map, Value};

/// the brands of the built-in catalogue (PBR); a name starting with one of them is a built-in model
pub const PBR: [&str; 9] = [
    "ROE",
    "Absen",
    "Unilumin",
    "INFiLED",
    "AOTO",
    "Gloshine",
    "YES TECH",
    "Owl Vision",
    "Aluvision",
];
/// the wall keys of the eight figures
pub const KEYS: [&str; 8] = ["wmm", "hmm", "tw", "th", "pitch", "kg", "wmax", "dmm"];

pub type Fig = [f64; 8];
/// the user's tiles in the order they were made
pub type Ut = Vec<(String, Fig)>;

pub fn ok(a: &[f64]) -> bool {
    a.len() == 8 && a.iter().all(|x| x.is_finite() && *x > 0.0)
}
fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}
/// utBad(): names that cannot be own tiles
pub fn bad(n: &str) -> bool {
    n.is_empty() || n == "Custom" || PBR.iter().any(|b| n.starts_with(&format!("{b} ")))
}
pub fn get<'a>(ut: &'a Ut, n: &str) -> Option<&'a Fig> {
    ut.iter().find(|x| x.0 == n).map(|x| &x.1)
}
fn put(ut: &mut Ut, n: &str, a: Fig) {
    match ut.iter_mut().find(|x| x.0 == n) {
        Some(x) => x.1 = a,
        None => ut.push((n.to_string(), a)),
    }
}
fn builtin(n: &str) -> Option<Fig> {
    tables()
        .model(n)
        .map(|m| [m.wmm, m.hmm, m.pxw, m.pxh, m.pitch, m.kg, m.wmax, m.dmm])
}
/// Object.hasOwn(P, n): a built-in or own model of that name
fn known(ut: &Ut, n: &str) -> Option<Fig> {
    get(ut, n).copied().or_else(|| builtin(n))
}

/// the selected wall's eight figures
pub fn cur(p: &Project) -> Fig {
    KEYS.map(|k| p.get_f(k))
}
/// puts a model's figures on the selected wall
pub fn apply(p: &mut Project, a: &Fig) {
    for (k, v) in KEYS.iter().zip(a) {
        p.wall_mut().insert(k.to_string(), num(*v));
    }
}

/// the stored form (tiles.json and a project's `ut`)
pub fn to_json(ut: &Ut) -> Map<String, Value> {
    ut.iter()
        .map(|(n, a)| {
            (
                n.clone(),
                json!(a.iter().map(|v| num(*v)).collect::<Vec<_>>()),
            )
        })
        .collect()
}
pub fn from_json(o: &Map<String, Value>) -> Ut {
    o.iter()
        .filter_map(|(n, v)| {
            let a: Vec<f64> = v
                .as_array()?
                .iter()
                .map(|x| x.as_f64().unwrap_or(f64::NAN))
                .collect();
            (ok(&a) && !bad(n))
                .then(|| (n.clone(), [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]]))
        })
        .collect()
}

/// the own models the project's walls use, for its `ut`
pub fn sync(p: &mut Project, ut: &Ut) {
    let mut o = Map::new();
    let cur = p.get_s("preset");
    for n in p
        .cvs
        .iter()
        .flat_map(|c| c.walls.iter())
        .filter_map(|w| w.get("preset").and_then(|v| v.as_str()))
        .chain([cur.as_str()])
    {
        if let Some(a) = get(ut, n) {
            o.insert(
                n.to_string(),
                json!(a.iter().map(|v| num(*v)).collect::<Vec<_>>()),
            );
        }
    }
    if o.is_empty() {
        p.keep.remove("ut");
    } else {
        p.keep.insert("ut".into(), Value::Object(o));
    }
}

/// utFromProject(): adds a project's own models to the library. A model of the same name with other figures comes in
/// as "<name> (from project)" and the project's walls are pointed at it, so opening a project never changes its
/// numbers. Returns whether the library changed.
pub fn from_project(p: &mut Project, ut: &mut Ut) -> bool {
    let Some(o) = p.keep.get("ut").and_then(|v| v.as_object()).cloned() else {
        return false;
    };
    let mut map: Vec<(String, String)> = vec![];
    let mut changed = false;
    for (n, a) in from_json(&o) {
        let mut m = n.clone();
        if known(ut, &n).is_some_and(|b| !same(&b, &a)) {
            m = format!("{n} (from project)");
            let mut i = 2;
            while known(ut, &m).is_some_and(|b| !same(&b, &a)) {
                m = format!("{n} (from project {i})");
                i += 1;
            }
            map.push((n.clone(), m.clone()));
        }
        if get(ut, &m).is_none() {
            put(ut, &m, a);
            changed = true;
        }
    }
    if !map.is_empty() {
        for c in p.cvs.iter_mut() {
            for w in c.walls.iter_mut() {
                let pr = w
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some((_, m)) = map.iter().find(|x| x.0 == pr) {
                    w.insert("preset".into(), json!(m));
                }
            }
        }
        sync(p, ut);
    }
    changed
}

/// utAuto(): a figure of the tile was edited by hand. A built-in model is copied to a new own model ("<name>
/// (custom)") so the built-in stays unchanged; an own model is updated. Returns the message for a new model.
pub fn auto(p: &mut Project, ut: &mut Ut) -> Option<String> {
    let a = cur(p);
    if !ok(&a) {
        return None;
    }
    let mut n = p.get_s("preset");
    let mut msg = None;
    if get(ut, &n).is_none() {
        let base = if !n.is_empty() && n != "Custom" {
            PBR.iter()
                .find_map(|b| n.strip_prefix(&format!("{b} ")))
                .unwrap_or(&n)
                .to_string()
        } else {
            "Custom tile".to_string()
        };
        let mut m = format!("{base} (custom)");
        let mut i = 2;
        while known(ut, &m).is_some() {
            m = format!("{base} (custom {i})");
            i += 1;
        }
        n = m;
        msg = Some(format!("Saved as your own tile \"{n}\" under Custom."));
    }
    put(ut, &n, a);
    p.wall_mut().insert("preset".into(), json!(n));
    sync(p, ut);
    msg
}

/// utSaveCur(): Save name. Names (or renames) the selected own tile, or saves the current figures under that name.
/// Also returns the receiving card files whose model links changed (to store).
pub fn save_cur(
    p: &mut Project,
    ut: &mut Ut,
    rc: &mut [crate::rc::RcFile],
    name: &str,
) -> Result<(String, Vec<String>), String> {
    let mut n: String = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect();
    if n.is_empty() {
        return Err("Type a name for your tile preset first.".into());
    }
    if n == "Custom" || PBR.iter().any(|b| n.starts_with(&format!("{b} "))) {
        n = format!("My {n}");
    }
    if builtin(&n).is_some() && get(ut, &n).is_none() {
        return Err(format!("\"{n}\" is a built-in model. Pick another name."));
    }
    let a = cur(p);
    if !ok(&a) {
        return Err("Fill in every tile field (all must be above zero).".into());
    }
    let old = p.get_s("preset");
    let mut touched = vec![];
    if get(ut, &old).is_some() && old != n {
        if get(ut, &n).is_some() {
            return Err(format!("You already have a tile called \"{n}\"."));
        }
        ut.retain(|x| x.0 != old);
        for c in p.cvs.iter_mut() {
            for w in c.walls.iter_mut() {
                if w.get("preset").and_then(|v| v.as_str()) == Some(&old) {
                    w.insert("preset".into(), json!(n));
                }
            }
        }
        for r in rc.iter_mut() {
            if let Some(m) = r.models.iter_mut().find(|m| **m == old) {
                *m = n.clone();
                touched.push(r.id.clone());
            }
        }
    }
    let had = get(ut, &n).is_some();
    put(ut, &n, a);
    p.wall_mut().insert("preset".into(), json!(n));
    sync(p, ut);
    Ok((
        format!(
            "{} \"{n}\" in your tiles. It is stored in this app and in every project that uses it.",
            if had { "Updated" } else { "Saved" }
        ),
        touched,
    ))
}

/// utDelCur(): deletes the selected own tile; walls that used it keep their figures as Custom
pub fn del_cur(p: &mut Project, ut: &mut Ut) -> Option<String> {
    let n = p.get_s("preset");
    get(ut, &n)?;
    ut.retain(|x| x.0 != n);
    for c in p.cvs.iter_mut() {
        for w in c.walls.iter_mut() {
            if w.get("preset").and_then(|v| v.as_str()) == Some(&n) {
                w.insert("preset".into(), json!("Custom"));
            }
        }
    }
    sync(p, ut);
    Some(format!(
        "Deleted \"{n}\". Walls using it keep their values as Custom."
    ))
}

/// Find a tile: the models whose name contains the text (case does not matter), own tiles after built-in ones, with
/// the line shown under each (series or brand · pitch · size)
pub fn find(ut: &Ut, q: &str, max: usize) -> Vec<(String, String)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let tser = tables().get("TSER");
    let brand = |k: &str| {
        PBR.iter()
            .find(|b| k.starts_with(&format!("{b} ")))
            .copied()
            .unwrap_or("Custom")
    };
    let js = crate::info::js;
    tables()
        .model_names()
        .into_iter()
        .filter(|k| *k != "Custom" && get(ut, k).is_none())
        .map(|k| {
            let m = tables().model(k).unwrap_or_default();
            (
                k.to_string(),
                format!(
                    "{} · {} mm · {}×{}",
                    tser.get(k).and_then(|v| v.as_str()).unwrap_or(brand(k)),
                    js(m.pitch),
                    js(m.wmm),
                    js(m.hmm)
                ),
            )
        })
        .chain(
            ut.iter()
                .map(|(n, _)| (n.clone(), "Custom · your tile".to_string())),
        )
        .filter(|(k, _)| k.to_lowercase().contains(&q))
        .take(max)
        .collect()
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn own_tiles() {
        let mut p = Project::default();
        let mut ut: Ut = vec![];
        p.set("preset", "ROE Black Pearl BP2V2");
        p.set("pitch", "3");
        assert_eq!(
            auto(&mut p, &mut ut).as_deref(),
            Some("Saved as your own tile \"Black Pearl BP2V2 (custom)\" under Custom.")
        );
        assert_eq!(p.get_s("preset"), "Black Pearl BP2V2 (custom)");
        assert_eq!(get(&ut, "Black Pearl BP2V2 (custom)").unwrap()[4], 3.0);
        // a second edit updates the same tile
        p.set("kg", "12");
        assert_eq!(auto(&mut p, &mut ut), None);
        assert_eq!(ut.len(), 1);
        // rename
        let mut rc = vec![crate::rc::RcFile {
            id: "x".into(),
            models: vec!["Black Pearl BP2V2 (custom)".into()],
            ..Default::default()
        }];
        let (m, touched) = save_cur(&mut p, &mut ut, &mut rc, "  Venue   panel ").unwrap();
        assert!(m.starts_with("Saved \"Venue panel\""));
        assert_eq!(touched, vec!["x".to_string()]);
        assert_eq!(rc[0].models[0], "Venue panel");
        assert_eq!(p.get_s("preset"), "Venue panel");
        assert!(save_cur(&mut p, &mut ut, &mut rc, "ROE Black Pearl BP2V2")
            .unwrap()
            .0
            .contains("My ROE Black Pearl BP2V2"));
        assert_eq!(
            p.keep
                .get("ut")
                .and_then(|v| v.as_object())
                .map(|o| o.len()),
            Some(1)
        );
        // a project with a same-named tile of other figures comes in renamed
        let mut q = p.clone();
        let mut other: Ut = vec![(
            "My ROE Black Pearl BP2V2".into(),
            [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        )];
        assert!(from_project(&mut q, &mut other));
        assert_eq!(q.get_s("preset"), "My ROE Black Pearl BP2V2 (from project)");
        // delete: walls keep their figures as Custom
        assert!(del_cur(&mut p, &mut ut).is_some());
        assert_eq!(p.get_s("preset"), "Custom");
        assert!(ut.is_empty() || get(&ut, "My ROE Black Pearl BP2V2").is_none());
        assert_eq!(
            find(&ut, "bp2v2", 3).first().map(|x| x.0.as_str()),
            Some("ROE Black Pearl BP2V2")
        );
    }
}
