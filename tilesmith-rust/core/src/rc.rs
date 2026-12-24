//! NovaStar receiving card files (.rcfg / .rcfgx): a library on this computer, each file linked to the tile models it
//! is used with, with vendor / source and revision. A wall picks one (wall key `rcfg` = file id = SHA-256 of the
//! bytes). Saved projects carry the files their walls use (`rc`, base64); opening one adds them to the library.
//! Processor config downloads include them.
use crate::project::Project;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RcFile {
    pub id: String,
    pub name: String,
    pub ext: String,
    pub size: usize,
    pub data: Vec<u8>,
    pub models: Vec<String>,
    pub vendor: String,
    pub revision: String,
    pub added: String,
}

/// rcLabel(): name · vendor · rev revision
pub fn label(r: &RcFile) -> String {
    let mut s = r.name.clone();
    if !r.vendor.is_empty() {
        s += &format!(" · {}", r.vendor);
    }
    if !r.revision.is_empty() {
        s += &format!(" · rev {}", r.revision);
    }
    s
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

impl RcFile {
    /// the stored form, the same as one entry of a project's `rc`
    pub fn to_json(&self) -> Value {
        json!({"name": self.name, "ext": self.ext, "vendor": self.vendor, "revision": self.revision, "models": self.models, "added": self.added, "data": b64e(&self.data)})
    }
    /// one entry of a project's `rc` (checked like today's app)
    pub fn from_json(id: &str, x: &Value) -> Option<RcFile> {
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return None;
        }
        let d = b64d(x.get("data")?.as_str()?)?;
        let s = |k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let ext = if s("ext") == "rcfg" { "rcfg" } else { "rcfgx" };
        let name = match x.get("name").and_then(|v| v.as_str()) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => format!("receiving-card.{ext}"),
        };
        Some(RcFile {
            id: id.into(),
            name: cut(&name, 120),
            ext: ext.into(),
            size: d.len(),
            data: d,
            models: x
                .get("models")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            vendor: cut(&s("vendor"), 60),
            revision: cut(&s("revision"), 40),
            added: s("added"),
        })
    }
}

/// rcForProject(): the files the project's walls use, for its `rc`
pub fn for_project(p: &Project, lib: &[RcFile]) -> Map<String, Value> {
    let mut o = Map::new();
    for c in &p.cvs {
        for w in &c.walls {
            let id = w.get("rcfg").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(r) = lib.iter().find(|r| r.id == id) {
                if !o.contains_key(id) {
                    o.insert(id.to_string(), r.to_json());
                }
            }
        }
    }
    o
}

/// puts the used files into the project (kept parts, written on save); files the library lacks stay as they were
pub fn sync(p: &mut Project, lib: &[RcFile]) {
    let mut o = for_project(p, lib);
    if let Some(old) = p.keep.get("rc").and_then(|v| v.as_object()) {
        let used: Vec<String> = p
            .cvs
            .iter()
            .flat_map(|c| c.walls.iter())
            .filter_map(|w| w.get("rcfg").and_then(|v| v.as_str()).map(String::from))
            .collect();
        for (k, v) in old {
            if !o.contains_key(k) && used.contains(k) {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    if o.is_empty() {
        p.keep.remove("rc");
    } else {
        p.keep.insert("rc".into(), Value::Object(o));
    }
}

/// rcFromProject(): adds a project's files to the library (known ones get the project's model links). Returns the
/// files added or changed, to store, and how many were new.
pub fn from_project(p: &Project, lib: &mut Vec<RcFile>) -> (Vec<String>, usize) {
    let Some(o) = p.keep.get("rc").and_then(|v| v.as_object()) else {
        return (vec![], 0);
    };
    let (mut touched, mut n) = (vec![], 0);
    for (id, x) in o {
        if let Some(r) = lib.iter_mut().find(|r| r.id == *id) {
            for m in x
                .get("models")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
                .filter_map(|m| m.as_str())
            {
                if !r.models.iter().any(|q| q == m) {
                    r.models.push(m.into());
                }
            }
            touched.push(id.clone());
        } else if let Some(r) = RcFile::from_json(id, x) {
            lib.push(r);
            touched.push(id.clone());
            n += 1;
        }
    }
    (touched, n)
}

/// rcNote(): the line under the receiving card file controls
pub fn note(lib: &[RcFile], preset: &str, sel: Option<&RcFile>) -> String {
    let mine = lib
        .iter()
        .filter(|r| r.models.iter().any(|m| m == preset))
        .count();
    match sel {
        Some(r) => format!(
            "{} KB, added {}, used with {}. Saved projects carry it, and processor config downloads include it.",
            (r.size as f64 / 1024.0).round(),
            r.added.chars().take(10).collect::<String>(),
            r.models.join(", ")
        ),
        None if mine > 0 => format!("{mine} file{} in your library for {preset}.", if mine > 1 { "s" } else { "" }),
        None => format!("No receiving card file for {preset} yet. Add one (from NovaLCT: Receiving Card › Export) to keep it with this tile; a tile can have several (batches, card versions, vendor revisions)."),
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64e(d: &[u8]) -> String {
    let mut o = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                o.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

pub fn b64d(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// rcId(): SHA-256 of the bytes in hex, so the same file added twice is stored once
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut m = data.to_vec();
    let bl = (data.len() as u64).wrapping_mul(8);
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bl.to_be_bytes());
    for ch in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([ch[4 * i], ch[4 * i + 1], ch[4 * i + 2], ch[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch_ = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch_)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn sha_and_b64() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        for s in ["", "a", "ab", "abc", "abcd", "hello world!"] {
            assert_eq!(b64d(&b64e(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(b64e(b"hello"), "aGVsbG8=");
    }
}
