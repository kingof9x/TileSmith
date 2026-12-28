//! The Hand-drawn crew, ported from today's app (rbSetup, rbPose, the ink shader in initRB): two Microsoft Rocketbox
//! avatars (MIT licence, https://github.com/microsoft/Microsoft-Rocketbox), a man and a woman in hard hat and hi-vis
//! vest, posed from the same skeleton as the other styles (solve()), with their motion-captured walk blended in,
//! then drawn with ink outlines, colour flattened into bands, hatched shadows and a slight line wobble.
//!
//! Today's app draws them with three.js on the graphics card. Here the same steps run on the CPU: the model is
//! skinned, rasterised into a colour, normal and depth picture of the box round the figure, and the ink shader runs
//! over those pictures. assets/rocketbox.bin comes from today's app's files via tools/rb_export.js (three.js's own FBX
//! loader), so the meshes, bones and walk are the same numbers.
use crate::c2d::C2;
use crate::crew::{Look, Mem};
use crate::cx::{add, ik, loc, mul, sub, v3, Tl, J, K, V3};
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::{Color, Pixmap};

// ---------- small vector and rotation maths (the same as three.js's)

fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn cross(a: V3, b: V3) -> V3 {
    v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    mul(a, 1.0 / if l > 0.0 { l } else { 1.0 })
}

#[derive(Clone, Copy, Debug)]
struct Q {
    x: f64,
    y: f64,
    z: f64,
    w: f64,
}
const QI: Q = Q { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

impl Q {
    fn mul(self, b: Q) -> Q {
        let a = self;
        Q {
            x: a.x * b.w + a.w * b.x + a.y * b.z - a.z * b.y,
            y: a.y * b.w + a.w * b.y + a.z * b.x - a.x * b.z,
            z: a.z * b.w + a.w * b.z + a.x * b.y - a.y * b.x,
            w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
        }
    }
    fn inv(self) -> Q {
        Q { x: -self.x, y: -self.y, z: -self.z, w: self.w }
    }
    fn rot(self, v: V3) -> V3 {
        let (qx, qy, qz, qw) = (self.x, self.y, self.z, self.w);
        let tx = 2.0 * (qy * v.z - qz * v.y);
        let ty = 2.0 * (qz * v.x - qx * v.z);
        let tz = 2.0 * (qx * v.y - qy * v.x);
        v3(v.x + qw * tx + qy * tz - qz * ty, v.y + qw * ty + qz * tx - qx * tz, v.z + qw * tz + qx * ty - qy * tx)
    }
    /// Euler angles in three.js's 'YXZ' order (yaw about y, then pitch about x)
    fn yxz(pitch: f64, yaw: f64) -> Q {
        let (c1, c2) = ((pitch / 2.0).cos(), (yaw / 2.0).cos());
        let (s1, s2) = ((pitch / 2.0).sin(), (yaw / 2.0).sin());
        Q { x: s1 * c2, y: c1 * s2, z: -s1 * s2, w: c1 * c2 }
    }
    fn slerp(self, b: Q, t: f64) -> Q {
        if t == 0.0 {
            return self;
        }
        if t == 1.0 {
            return b;
        }
        let a = self;
        let mut c = a.w * b.w + a.x * b.x + a.y * b.y + a.z * b.z;
        let b = if c < 0.0 {
            c = -c;
            Q { x: -b.x, y: -b.y, z: -b.z, w: -b.w }
        } else {
            b
        };
        if c >= 1.0 {
            return a;
        }
        let sq = 1.0 - c * c;
        if sq <= f64::EPSILON {
            let s = 1.0 - t;
            let r = Q { x: s * a.x + t * b.x, y: s * a.y + t * b.y, z: s * a.z + t * b.z, w: s * a.w + t * b.w };
            let l = (r.x * r.x + r.y * r.y + r.z * r.z + r.w * r.w).sqrt();
            return Q { x: r.x / l, y: r.y / l, z: r.z / l, w: r.w / l };
        }
        let sn = sq.sqrt();
        let h = sn.atan2(c);
        let (ra, rb) = (((1.0 - t) * h).sin() / sn, (t * h).sin() / sn);
        Q { x: a.x * ra + b.x * rb, y: a.y * ra + b.y * rb, z: a.z * ra + b.z * rb, w: a.w * ra + b.w * rb }
    }
    /// from a rotation matrix (m[row][col])
    fn of_mat(m: [[f64; 3]; 3]) -> Q {
        let (m11, m12, m13) = (m[0][0], m[0][1], m[0][2]);
        let (m21, m22, m23) = (m[1][0], m[1][1], m[1][2]);
        let (m31, m32, m33) = (m[2][0], m[2][1], m[2][2]);
        let tr = m11 + m22 + m33;
        if tr > 0.0 {
            let s = 0.5 / (tr + 1.0).sqrt();
            Q { w: 0.25 / s, x: (m32 - m23) * s, y: (m13 - m31) * s, z: (m21 - m12) * s }
        } else if m11 > m22 && m11 > m33 {
            let s = 2.0 * (1.0 + m11 - m22 - m33).sqrt();
            Q { w: (m32 - m23) / s, x: 0.25 * s, y: (m12 + m21) / s, z: (m13 + m31) / s }
        } else if m22 > m33 {
            let s = 2.0 * (1.0 + m22 - m11 - m33).sqrt();
            Q { w: (m13 - m31) / s, x: (m12 + m21) / s, y: 0.25 * s, z: (m23 + m32) / s }
        } else {
            let s = 2.0 * (1.0 + m33 - m11 - m22).sqrt();
            Q { w: (m21 - m12) / s, x: (m13 + m31) / s, y: (m23 + m32) / s, z: 0.25 * s }
        }
    }
}

/// a frame from two directions: x along a1, y along a2 made square to it (columns x, y, z)
fn basis(a1: V3, a2: V3) -> [V3; 3] {
    let x = norm(a1);
    let y = norm(sub(a2, mul(x, dot(a2, x))));
    [x, y, cross(x, y)]
}
/// the turn that takes rest directions (r1, r2) to posed ones (d, h)
fn aim(d: V3, h: V3, r1: V3, r2: V3) -> Q {
    let (a, b) = (basis(d, h), basis(r1, r2));
    let g = |v: V3, i: usize| [v.x, v.y, v.z][i];
    let mut m = [[0.0; 3]; 3];
    for (r, row) in m.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| g(a[k], r) * g(b[k], c)).sum();
        }
    }
    Q::of_mat(m)
}

type M4 = [f64; 16];
fn m4_mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}
fn m4_trs(t: V3, q: Q) -> M4 {
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [1.0 - (yy + zz), xy + wz, xz - wy, 0.0, xy - wz, 1.0 - (xx + zz), yz + wx, 0.0, xz + wy, yz - wx, 1.0 - (xx + yy), 0.0, t.x, t.y, t.z, 1.0]
}
fn m4_inv(m: &M4) -> M4 {
    // general 4x4 inverse (three.js Matrix4.invert)
    let n = m;
    let (n11, n21, n31, n41) = (n[0], n[1], n[2], n[3]);
    let (n12, n22, n32, n42) = (n[4], n[5], n[6], n[7]);
    let (n13, n23, n33, n43) = (n[8], n[9], n[10], n[11]);
    let (n14, n24, n34, n44) = (n[12], n[13], n[14], n[15]);
    let t11 = n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44 + n22 * n33 * n44;
    let t12 = n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44 - n12 * n33 * n44;
    let t13 = n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44 + n12 * n23 * n44;
    let t14 = n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34;
    let det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
    if det == 0.0 {
        return [0.0; 16];
    }
    let d = 1.0 / det;
    [
        t11 * d,
        (n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43 + n21 * n34 * n43 + n23 * n31 * n44 - n21 * n33 * n44) * d,
        (n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42 - n21 * n34 * n42 - n22 * n31 * n44 + n21 * n32 * n44) * d,
        (n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42 + n21 * n33 * n42 + n22 * n31 * n43 - n21 * n32 * n43) * d,
        t12 * d,
        (n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43 - n11 * n34 * n43 - n13 * n31 * n44 + n11 * n33 * n44) * d,
        (n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42 + n11 * n34 * n42 + n12 * n31 * n44 - n11 * n32 * n44) * d,
        (n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42 - n11 * n33 * n42 - n12 * n31 * n43 + n11 * n32 * n43) * d,
        t13 * d,
        (n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43 + n11 * n24 * n43 + n13 * n21 * n44 - n11 * n23 * n44) * d,
        (n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42 - n11 * n24 * n42 - n12 * n21 * n44 + n11 * n22 * n44) * d,
        (n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42 + n11 * n23 * n42 + n12 * n21 * n43 - n11 * n22 * n43) * d,
        t14 * d,
        (n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33 - n11 * n24 * n33 - n13 * n21 * n34 + n11 * n23 * n34) * d,
        (n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32 + n11 * n24 * n32 + n12 * n21 * n34 - n11 * n22 * n34) * d,
        (n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32 - n11 * n23 * n32 - n12 * n21 * n33 + n11 * n22 * n33) * d,
    ]
}

// ---------- the models

struct Node {
    name: String,
    parent: i32,
    bone: bool,
    t: V3,
    q: Q,
}

struct Track {
    node: usize,
    pos: bool,
    times: Vec<f32>,
    vals: Vec<f32>,
}

struct Tex {
    w: usize,
    h: usize,
    /// RGBA, as in the file (sRGB)
    px: Vec<u8>,
}

/// what a material is: body (vest repainted), head (skin tint), helmet (hat colour)
#[derive(Clone, Copy, PartialEq)]
enum Mat {
    Body,
    Head,
    Helmet,
    Other,
}

struct Model {
    nodes: Vec<Node>,
    mesh: usize,
    bones: Vec<usize>,
    inv: Vec<M4>,
    bind: M4,
    pos: Vec<f32>,
    nor: Vec<f32>,
    uv: Vec<f32>,
    si: Vec<u16>,
    sw: Vec<f32>,
    /// material of each triangle, and each material's kind and texture
    tri_mat: Vec<u8>,
    mats: Vec<(Mat, Option<Arc<Tex>>)>,
    tracks: Vec<Track>,
    dur: f64,
    stride: f64,
    // from rbSetup
    h: f64,
    k: K,
    l: [f64; 4],
    rest_w: Vec<Q>,
    root_rest: V3,
    hip_off: V3,
    rd: HashMap<&'static str, V3>,
    b: HashMap<&'static str, usize>,
}

/// the two figures: name, height (1 = the man)
const RBM: [f64; 2] = [1.0, 0.94];
/// which figure each crew member is (man, woman, man, man, woman, man), like today's app
const RBDEF: [usize; 6] = [0, 1, 0, 0, 1, 0];
pub(crate) fn rb_of(ix: i64) -> usize {
    RBDEF[ix.rem_euclid(6) as usize]
}
/// the height of crew member ix's figure (the woman is a little shorter)
pub(crate) fn height(ix: i64) -> f64 {
    RBM[rb_of(ix)]
}

const RBB: [&str; 22] = [
    "Pelvis", "Spine", "Spine1", "Spine2", "Neck", "Head", "L_Clavicle", "L_UpperArm", "L_Forearm", "L_Hand", "R_Clavicle", "R_UpperArm", "R_Forearm", "R_Hand", "L_Thigh", "L_Calf", "L_Foot", "L_Toe0", "R_Thigh", "R_Calf", "R_Foot", "R_Toe0",
];

fn models() -> Option<&'static Vec<Model>> {
    static M: OnceLock<Option<Vec<Model>>> = OnceLock::new();
    M.get_or_init(load).as_ref()
}

fn load() -> Option<Vec<Model>> {
    let raw = miniz_oxide::inflate::decompress_to_vec(include_bytes!("../assets/rocketbox.bin")).ok()?;
    if &raw[0..4] != b"RBX1" {
        return None;
    }
    let n = u32::from_le_bytes(raw[4..8].try_into().ok()?) as usize;
    let head: Value = serde_json::from_slice(&raw[8..8 + n]).ok()?;
    let blob = &raw[8 + n..];
    let part = |v: &Value| -> &[u8] {
        let (o, l) = (v[0].as_u64().unwrap_or(0) as usize, v[1].as_u64().unwrap_or(0) as usize);
        blob.get(o..o + l).unwrap_or(&[])
    };
    let f32s = |v: &Value| part(v).chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect::<Vec<f32>>();
    let u16s = |v: &Value| part(v).chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<u16>>();
    let mut tex: HashMap<String, Arc<Tex>> = HashMap::new();
    if let Some(o) = head["tex"].as_object() {
        for (k, v) in o {
            if let Ok(im) = image::load_from_memory(part(v)) {
                let im = im.to_rgba8();
                tex.insert(k.clone(), Arc::new(Tex { w: im.width() as usize, h: im.height() as usize, px: im.into_raw() }));
            }
        }
    }
    let mut out = vec![];
    for m in head["models"].as_array()? {
        let v3a = |v: &Value| v3(v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0), v[2].as_f64().unwrap_or(0.0));
        let nodes: Vec<Node> = m["nodes"]
            .as_array()?
            .iter()
            .map(|x| Node {
                name: x["n"].as_str().unwrap_or("").to_string(),
                parent: x["p"].as_i64().unwrap_or(-1) as i32,
                bone: x["bone"].as_bool().unwrap_or(false),
                t: v3a(&x["t"]),
                q: Q { x: x["q"][0].as_f64().unwrap_or(0.0), y: x["q"][1].as_f64().unwrap_or(0.0), z: x["q"][2].as_f64().unwrap_or(0.0), w: x["q"][3].as_f64().unwrap_or(1.0) },
            })
            .collect();
        let inv_f = f32s(&m["inv"]);
        let inv: Vec<M4> = inv_f.chunks_exact(16).map(|c| std::array::from_fn(|i| c[i] as f64)).collect();
        let bind: M4 = std::array::from_fn(|i| m["bind"][i].as_f64().unwrap_or(0.0));
        let pos = f32s(&m["pos"]);
        let mats: Vec<(Mat, Option<Arc<Tex>>)> = m["mats"]
            .as_array()?
            .iter()
            .map(|x| {
                let n = x["n"].as_str().unwrap_or("");
                let k = if n.contains("helmet") {
                    Mat::Helmet
                } else if n.contains("head") {
                    Mat::Head
                } else if n.contains("body") {
                    Mat::Body
                } else {
                    Mat::Other
                };
                (k, tex.get(x["map"].as_str().unwrap_or("")).cloned())
            })
            .collect();
        let ntri = pos.len() / 9;
        let mut tri_mat = vec![0u8; ntri];
        for g in m["groups"].as_array()? {
            let (s, c, mi) = (g["start"].as_u64()? as usize, g["count"].as_u64()? as usize, g["materialIndex"].as_u64()? as u8);
            for t in (s / 3)..((s + c) / 3).min(ntri) {
                tri_mat[t] = mi;
            }
        }
        let by_name: HashMap<String, usize> = nodes.iter().enumerate().map(|(i, n)| (n.name.clone(), i)).collect();
        let mut tracks = vec![];
        for t in m["tracks"].as_array()? {
            let name = t["n"].as_str().unwrap_or("");
            let (nn, prop) = name.rsplit_once('.').unwrap_or((name, ""));
            let Some(&node) = by_name.get(nn) else { continue };
            if !nodes[node].bone {
                continue;
            }
            tracks.push(Track { node, pos: prop == "position", times: f32s(&t["t"]), vals: f32s(&t["v"]) });
        }
        let dur = m["dur"].as_f64().unwrap_or(1.2);
        let mut md = Model {
            mesh: m["mesh"].as_u64()? as usize,
            bones: m["bones"].as_array()?.iter().map(|b| b.as_u64().unwrap_or(0) as usize).collect(),
            inv,
            bind,
            nor: f32s(&m["nor"]),
            uv: f32s(&m["uv"]),
            si: u16s(&m["si"]),
            sw: f32s(&m["sw"]),
            pos,
            tri_mat,
            mats,
            tracks,
            dur,
            stride: 120.0,
            h: 1.0,
            k: crate::cx::K0,
            l: [0.0; 4],
            rest_w: vec![],
            root_rest: v3(0.0, 0.0, 0.0),
            hip_off: v3(0.0, 0.0, 0.0),
            rd: HashMap::new(),
            b: HashMap::new(),
            nodes,
        };
        setup(&mut md, &by_name);
        out.push(md);
    }
    (out.len() == 2).then_some(out)
}

/// rbSetup(): each bone's rest pose, the body proportions for solve(), and the walk with its forward travel taken out
fn setup(m: &mut Model, by: &HashMap<String, usize>) {
    let ps = Pose::rest(m);
    m.rest_w = (0..m.nodes.len()).map(|i| ps.wq(m, i)).collect();
    let rest_p: Vec<V3> = (0..m.nodes.len()).map(|i| ps.wp(m, i)).collect();
    let root = by.get("Bip01").copied().unwrap_or(0);
    m.b.insert("root", root);
    for n in RBB {
        if let Some(&i) = by.get(&format!("Bip01_{n}")) {
            m.b.insert(n, i);
        }
    }
    let p = |n: &str| rest_p[*m.b.get(n).unwrap_or(&0)];
    let d = |a: &str, b: &str| len(sub(p(a), p(b)));
    let h = p("Head").y + 19.0;
    m.h = h;
    m.root_rest = m.nodes[root].t;
    let lm = mul(add(p("L_Thigh"), p("R_Thigh")), 0.5);
    m.hip_off = sub(rest_p[root], lm);
    m.k = K {
        hip: lm.y / h,
        th: d("L_Thigh", "L_Calf") / h,
        sh: d("L_Calf", "L_Foot") / h,
        ank: p("L_Foot").y / h,
        hipw: p("L_Thigh").x.abs() / h,
        shw: p("L_UpperArm").x.abs() / h,
        sp: (p("L_UpperArm").y - lm.y) / h,
        ua: d("L_UpperArm", "L_Forearm") / h,
        fa: d("L_Forearm", "L_Hand") / h,
    };
    m.l = [d("L_UpperArm", "L_Forearm"), d("L_Forearm", "L_Hand"), d("L_Thigh", "L_Calf"), d("L_Calf", "L_Foot")];
    for (k, a, b) in [
        ("L_UpperArm", "L_UpperArm", "L_Forearm"),
        ("L_Forearm", "L_Forearm", "L_Hand"),
        ("R_UpperArm", "R_UpperArm", "R_Forearm"),
        ("R_Forearm", "R_Forearm", "R_Hand"),
        ("L_Thigh", "L_Thigh", "L_Calf"),
        ("L_Calf", "L_Calf", "L_Foot"),
        ("R_Thigh", "R_Thigh", "R_Calf"),
        ("R_Calf", "R_Calf", "R_Foot"),
    ] {
        m.rd.insert(k, norm(sub(p(b), p(a))));
    }
    // the motion-captured walk: keep rotations and the hips' bob and sway, drop the forward travel (exactly as
    // today's app does it, including its first key)
    if let Some(pt) = m.tracks.iter_mut().find(|t| t.pos && t.node == root) {
        let nk = pt.times.len();
        if nk > 0 {
            m.stride = (pt.vals[(nk - 1) * 3 + 2] - pt.vals[2]) as f64;
            for i in 0..nk {
                let v = pt.vals[2] as f64 + m.stride * pt.times[i] as f64 / m.dur;
                pt.vals[i * 3 + 2] -= v as f32;
            }
        }
    }
}

/// the posed node tree: each node's position and rotation in its parent (all scales are 1 in these models)
struct Pose {
    t: Vec<V3>,
    q: Vec<Q>,
}

impl Pose {
    fn rest(m: &Model) -> Pose {
        Pose { t: m.nodes.iter().map(|n| n.t).collect(), q: m.nodes.iter().map(|n| n.q).collect() }
    }
    fn wq(&self, m: &Model, i: usize) -> Q {
        let p = m.nodes[i].parent;
        if p < 0 {
            self.q[i]
        } else {
            self.wq(m, p as usize).mul(self.q[i])
        }
    }
    fn wp(&self, m: &Model, i: usize) -> V3 {
        let p = m.nodes[i].parent;
        if p < 0 {
            self.t[i]
        } else {
            let pp = p as usize;
            add(self.wp(m, pp), self.wq(m, pp).rot(self.t[i]))
        }
    }
    fn pwq(&self, m: &Model, i: usize) -> Q {
        let p = m.nodes[i].parent;
        if p < 0 {
            QI
        } else {
            self.wq(m, p as usize)
        }
    }
    /// setW(): turn node i so its rotation in the world is d2 times its rest rotation
    fn set_w(&mut self, m: &Model, i: usize, d2: Q) {
        self.q[i] = self.pwq(m, i).inv().mul(d2).mul(m.rest_w[i]);
    }
    fn world(&self, m: &Model) -> Vec<M4> {
        let mut w: Vec<M4> = Vec::with_capacity(m.nodes.len());
        for (i, n) in m.nodes.iter().enumerate() {
            let l = m4_trs(self.t[i], self.q[i]);
            w.push(if n.parent < 0 { l } else { m4_mul(&w[n.parent as usize], &l) });
        }
        w
    }
    /// the walk at time t: each animated bone's rotation, and the hips' position
    fn mixer(&mut self, m: &Model, t: f64) {
        for tr in &m.tracks {
            let n = tr.times.len();
            if n == 0 {
                continue;
            }
            let t = t as f32;
            let (i0, i1, f) = if t <= tr.times[0] {
                (0, 0, 0.0)
            } else if t >= tr.times[n - 1] {
                (n - 1, n - 1, 0.0)
            } else {
                let i = tr.times.partition_point(|&x| x <= t).max(1) - 1;
                (i, i + 1, ((t - tr.times[i]) / (tr.times[i + 1] - tr.times[i])) as f64)
            };
            if tr.pos {
                let g = |i: usize| v3(tr.vals[i * 3] as f64, tr.vals[i * 3 + 1] as f64, tr.vals[i * 3 + 2] as f64);
                let (a, b) = (g(i0), g(i1));
                self.t[tr.node] = add(a, mul(sub(b, a), f));
            } else {
                let g = |i: usize| Q { x: tr.vals[i * 4] as f64, y: tr.vals[i * 4 + 1] as f64, z: tr.vals[i * 4 + 2] as f64, w: tr.vals[i * 4 + 3] as f64 };
                self.q[tr.node] = g(i0).slerp(g(i1), f);
            }
        }
    }
}

/// the body proportions crew member ix's figure gives solve()
pub(crate) fn k_of(ix: i64) -> Option<K> {
    models().map(|v| v[rb_of(ix)].k)
}

/// the walk being blended in: weight and distance walked (in technician heights)
pub(crate) type Walk = Option<(f64, f64)>;

thread_local! {
    static BUFS: Cell<Option<Bufs>> = const { Cell::new(None) };
    /// the animation time, for the ink lines' wobble (they move 9 times a second, like today's app)
    static T: Cell<f64> = const { Cell::new(0.0) };
}
/// this thread's animation time (for drawing threads started from it)
pub(crate) fn time() -> f64 {
    T.with(|x| x.get())
}
/// sets the animation time as given (time() of another thread)
pub(crate) fn set_time_raw(t: f64) {
    T.with(|x| x.set(t));
}
pub(crate) fn set_time(t: f64) {
    // TS_INK_T fixes the wobble for the picture checks against today's app (tools/build.js)
    static FIX: OnceLock<Option<f64>> = OnceLock::new();
    let t = FIX.get_or_init(|| std::env::var("TS_INK_T").ok().and_then(|v| v.parse().ok())).unwrap_or(t);
    T.with(|x| x.set(t));
}

/// rbPose(): poses the model to match skeleton j (each bone turned to point where solve() says) and blends in the
/// motion-captured walk. Returns the posed tree.
fn pose(m: &Model, j: &J, xo: f64, walk: Walk) -> Pose {
    let h = m.h;
    let mut ps = Pose::rest(m);
    let b = |n: &str| *m.b.get(n).unwrap_or(&0);
    let tm = |v: V3| v3(xo + v.x * h, v.y * h, v.z * h);
    let z = v3(0.0, 0.0, 1.0);
    let qh = Q::yxz(j.lean * 0.35, j.yaw_p);
    let qc = Q::yxz(j.lean, j.yaw_c);
    let qd = Q::yxz(j.lean * 0.25 - j.hp * 0.7, j.yaw_h);
    let ho = qh.rot(m.hip_off);
    let p = tm(j.p);
    let root = b("root");
    ps.t[root] = add(p, ho);
    ps.set_w(m, root, qh);
    ps.set_w(m, b("Spine"), qh.slerp(qc, 0.4));
    ps.set_w(m, b("Spine1"), qh.slerp(qc, 0.8));
    ps.set_w(m, b("Spine2"), qc);
    ps.set_w(m, b("Neck"), qc.slerp(qd, 0.5));
    ps.set_w(m, b("Head"), qd);
    let left = loc(0.0, 0.0, -1.0, j.psi);
    let arms = |ps: &mut Pose, wt: Option<[f64; 2]>| {
        for i in 0..2 {
            let sd = if i == 1 { "R_" } else { "L_" };
            let w = wt.map(|x| x[i]).unwrap_or(1.0);
            if w <= 0.0 {
                continue;
            }
            let n = |s: &str| b(&format!("{sd}{s}"));
            if wt.is_none() {
                ps.set_w(m, n("Clavicle"), qc);
            }
            let (ua, la) = (n("UpperArm"), n("Forearm"));
            let sp = ps.wp(m, ua);
            let (jj, e) = ik(sp, tm(j.wr[i]), m.l[0], m.l[1], loc(-0.5, -1.0, if i == 1 { 0.7 } else { -0.7 }, j.yaw_c));
            let (d1, d2) = (sub(jj, sp), sub(e, jj));
            let mut hg = cross(d1, d2);
            if len(hg) < 1e-6 {
                hg = cross(d1, v3(0.0, -1.0, 0.0));
            }
            let r1 = m.rd[if i == 1 { "R_UpperArm" } else { "L_UpperArm" }];
            let r2 = m.rd[if i == 1 { "R_Forearm" } else { "L_Forearm" }];
            let (a1, a2) = (aim(d1, hg, r1, cross(r1, z)), aim(d2, hg, r2, cross(r2, z)));
            if w < 1.0 {
                let (cu, cf) = (ps.wq(m, ua), ps.wq(m, la));
                ps.set_w(m, ua, a1);
                let tu = ps.wq(m, ua);
                ps.set_w(m, la, a2);
                let tf = ps.wq(m, la);
                ps.q[ua] = ps.pwq(m, ua).inv().mul(cu.slerp(tu, w));
                ps.q[la] = ps.pwq(m, la).inv().mul(cf.slerp(tf, w));
            } else {
                ps.set_w(m, ua, a1);
                ps.set_w(m, la, a2);
            }
        }
    };
    arms(&mut ps, None);
    for i in 0..2 {
        let sd = if i == 1 { "R_" } else { "L_" };
        let n = |s: &str| b(&format!("{sd}{s}"));
        let (ul, ll, ft) = (n("Thigh"), n("Calf"), n("Foot"));
        let hp = ps.wp(m, ul);
        let (gj, ge) = ik(hp, tm(j.an[i]), m.l[2], m.l[3], loc(1.0, 0.1, if i == 1 { 0.18 } else { -0.18 }, j.psi));
        let (e1, e2) = (sub(gj, hp), sub(ge, gj));
        let mut kg = cross(e1, e2);
        if len(kg) < 1e-6 || dot(kg, left) < 0.0 {
            kg = left;
        }
        let r1 = m.rd[if i == 1 { "R_Thigh" } else { "L_Thigh" }];
        let r2 = m.rd[if i == 1 { "R_Calf" } else { "L_Calf" }];
        ps.set_w(m, ul, aim(e1, kg, r1, cross(z, r1)));
        ps.set_w(m, ll, aim(e2, kg, r2, cross(z, r2)));
        ps.set_w(m, ft, Q::yxz(j.fp[i], j.fy[i]));
    }
    // blend in the motion-captured walk, timed to the distance covered so the feet do not slide
    let w = walk.map(|x| x.0).unwrap_or(0.0);
    if w > 0.0 {
        let dist = walk.map(|x| x.1).unwrap_or(0.0);
        let pr = ps.t[root];
        let snap = ps.q.clone();
        let tt = ((dist * h / m.stride) * m.dur).rem_euclid(m.dur);
        ps.mixer(m, tt);
        let hq = Q { x: 0.0, y: (j.psi / 2.0).sin(), z: 0.0, w: (j.psi / 2.0).cos() };
        let cp = hq.rot(sub(ps.t[root], m.root_rest));
        ps.q[root] = hq.mul(ps.q[root]);
        let a = v3(xo + cp.x, m.root_rest.y + cp.y, cp.z);
        ps.t[root] = add(a, mul(sub(pr, a), 1.0 - w));
        for (i, n) in m.nodes.iter().enumerate() {
            if n.bone {
                ps.q[i] = snap[i].slerp(ps.q[i], w);
            }
        }
        if j.grip[0] > 0.0 || j.grip[1] > 0.0 {
            arms(&mut ps, Some(j.grip));
        }
    }
    ps
}

// ---------- colours

fn srgb_lin(c: f64) -> f64 {
    if c < 0.04045 {
        c * 0.0773993808
    } else {
        (c * 0.9478672986 + 0.0521327014).powf(2.4)
    }
}
fn lut() -> &'static [f32; 256] {
    static L: OnceLock<[f32; 256]> = OnceLock::new();
    L.get_or_init(|| std::array::from_fn(|i| srgb_lin(i as f64 / 255.0) as f32))
}
fn hexc(h: &str) -> [f64; 3] {
    let c = crate::rgb(h);
    [c.red() as f64, c.green() as f64, c.blue() as f64]
}

/// the body texture with the hi-vis vest repainted in the chosen vest colour (cached per colour)
fn vest_tex(src: &Arc<Tex>, vest: &str) -> Arc<Tex> {
    static C: OnceLock<Mutex<HashMap<(usize, String), Arc<Tex>>>> = OnceLock::new();
    let key = (Arc::as_ptr(src) as usize, vest.to_string());
    let c = C.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(t) = c.lock().unwrap().get(&key) {
        return t.clone();
    }
    let t = hexc(vest).map(|v| v * 255.0);
    let tm = t[0].max(t[1]).max(t[2]).max(1e-6);
    let mut px = src.px.clone();
    for p in px.chunks_exact_mut(4) {
        let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        if mx < 90.0 || mx - mn < mx * 0.62 || b > mn + 8.0 || g < r * 0.8 || g > r * 1.12 {
            continue;
        }
        let v = mx / 235.0;
        for i in 0..3 {
            p[i] = (t[i] * v * 255.0 / tm).min(255.0) as u8;
        }
    }
    let out = Arc::new(Tex { w: src.w, h: src.h, px });
    let mut g = c.lock().unwrap();
    if g.len() > 16 {
        g.clear();
    }
    g.insert(key, out.clone());
    out
}

/// bilinear texture sample (repeat wrap, the image's top row is v = 1), in linear colour
fn sample(t: &Tex, u: f32, v: f32) -> [f32; 3] {
    let l = lut();
    let x = u.rem_euclid(1.0) * t.w as f32 - 0.5;
    let y = (1.0 - v).rem_euclid(1.0) * t.h as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let wrap = |a: i64, n: usize| a.rem_euclid(n as i64) as usize;
    let (xa, xb) = (wrap(x0 as i64, t.w), wrap(x0 as i64 + 1, t.w));
    let (ya, yb) = (wrap(y0 as i64, t.h), wrap(y0 as i64 + 1, t.h));
    let g = |xx: usize, yy: usize, c: usize| l[t.px[(yy * t.w + xx) * 4 + c] as usize];
    std::array::from_fn(|c| {
        let a = g(xa, ya, c) + (g(xb, ya, c) - g(xa, ya, c)) * fx;
        let b = g(xa, yb, c) + (g(xb, yb, c) - g(xa, yb, c)) * fx;
        a + (b - a) * fy
    })
}

// ---------- drawing

/// the pictures the ink shader reads: colour (linear, alpha), normal (0..1) and depth, rows from the bottom
struct Bufs {
    w: usize,
    h: usize,
    col: Vec<[f32; 4]>,
    nor: Vec<[f32; 3]>,
    dep: Vec<f32>,
    /// the box drawn into (x0, y0, x1, y1)
    bb: (usize, usize, usize, usize),
}

impl Bufs {
    fn new(w: usize, h: usize) -> Bufs {
        Bufs { w, h, col: vec![[0.0; 4]; w * h], nor: vec![[0.5, 0.5, 1.0]; w * h], dep: vec![1.0; w * h], bb: (w, h, 0, 0) }
    }
    /// the buffers for a w x h box, kept between frames (only the part drawn last time is cleared)
    fn take(w: usize, h: usize) -> Bufs {
        let b = BUFS.with(|c| c.take());
        match b {
            Some(mut b) if b.w == w && b.h == h => {
                let (x0, y0, x1, y1) = b.bb;
                for y in y0..y1.min(h) {
                    let r = y * w;
                    b.col[r + x0..r + x1].fill([0.0; 4]);
                    b.nor[r + x0..r + x1].fill([0.5, 0.5, 1.0]);
                    b.dep[r + x0..r + x1].fill(1.0);
                }
                b.bb = (w, h, 0, 0);
                b
            }
            _ => Bufs::new(w, h),
        }
    }
    fn give(self) {
        BUFS.with(|c| c.set(Some(self)));
    }
    /// one triangle: screen points (x, y from the bottom, depth), per-corner normal and texture coordinate; shade()
    /// gives the colour from the normal and texture coordinate
    fn tri(&mut self, p: [[f32; 3]; 3], n: [[f32; 3]; 3], uv: [[f32; 2]; 3], shade: &dyn Fn([f32; 3], [f32; 2]) -> [f32; 3]) {
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        // only the faces turned towards the camera (anticlockwise), like three.js's default
        if area <= 0.0 {
            return;
        }
        let minx = p.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxx = (p.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil() as isize).min(self.w as isize - 1);
        let miny = p.iter().map(|q| q[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxy = (p.iter().map(|q| q[1]).fold(f32::MIN, f32::max).ceil() as isize).min(self.h as isize - 1);
        if maxx < 0 || maxy < 0 {
            return;
        }
        let (maxx, maxy) = (maxx as usize, maxy as usize);
        let ia = 1.0 / area;
        for y in miny..=maxy {
            let py = y as f32 + 0.5;
            for x in minx..=maxx {
                let px = x as f32 + 0.5;
                let w0 = ((p[2][0] - p[1][0]) * (py - p[1][1]) - (p[2][1] - p[1][1]) * (px - p[1][0])) * ia;
                let w1 = ((p[0][0] - p[2][0]) * (py - p[2][1]) - (p[0][1] - p[2][1]) * (px - p[2][0])) * ia;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let d = w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2];
                let i = y * self.w + x;
                if d >= self.dep[i] || !(0.0..=1.0).contains(&d) {
                    continue;
                }
                let nn = [0, 1, 2].map(|c| w0 * n[0][c] + w1 * n[1][c] + w2 * n[2][c]);
                let nl = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt().max(1e-9);
                let nn = nn.map(|v| v / nl);
                let tuv = [0, 1].map(|c| w0 * uv[0][c] + w1 * uv[1][c] + w2 * uv[2][c]);
                let c = shade(nn, tuv);
                self.dep[i] = d;
                self.col[i] = [c[0], c[1], c[2], 1.0];
                self.nor[i] = nn.map(|v| v * 0.5 + 0.5);
                self.bb = (self.bb.0.min(x), self.bb.1.min(y), self.bb.2.max(x + 1), self.bb.3.max(y + 1));
            }
        }
    }
}

/// Lambert light like today's three.js scene: a directional light up and to the left, and a sky / ground light
fn lambert(n: [f32; 3], diffuse: [f32; 3]) -> [f32; 3] {
    const L: [f32; 3] = [-0.4794633, 0.6164528, 0.6849476];
    const GROUND: [f32; 3] = [0.627451, 0.6509804, 0.7215686];
    let dl = (n[0] * L[0] + n[1] * L[1] + n[2] * L[2]).max(0.0) * 0.95;
    let hw = 0.5 * n[1] + 0.5;
    std::array::from_fn(|c| diffuse[c] * (dl + (GROUND[c] + (1.0 - GROUND[c]) * hw) * 0.8))
}

fn h1(x: f32, y: f32) -> f32 {
    let v = (x * 127.1 + y * 311.7).sin() * 43758.547;
    v - v.floor()
}
fn n2(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (mut fx, mut fy) = (x - ix, y - iy);
    fx = fx * fx * (3.0 - 2.0 * fx);
    fy = fy * fy * (3.0 - 2.0 * fy);
    let a = h1(ix, iy) + (h1(ix + 1.0, iy) - h1(ix, iy)) * fx;
    let b = h1(ix, iy + 1.0) + (h1(ix + 1.0, iy + 1.0) - h1(ix, iy + 1.0)) * fx;
    a + (b - a) * fy
}
fn lum(c: [f32; 3]) -> f32 {
    c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114
}
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// the ink shader over the box: inked outlines where depth, normal or brightness jump, colour flattened into five
/// bands, hatching in the darkest band, paper-like grain, and a slight wobble that changes 9 times a second
/// Returns the picture of the drawn part only, and where it sits in the box (left, top, from the box's top-left)
fn ink(b: &Bufs, seed: f32) -> Option<(Pixmap, usize, usize)> {
    let (w, h) = (b.w, b.h);
    if b.bb.0 >= b.bb.2 {
        return None;
    }
    let pad = 5;
    let (x0, y0) = (b.bb.0.saturating_sub(pad), b.bb.1.saturating_sub(pad));
    let (x1, y1) = ((b.bb.2 + pad).min(w), (b.bb.3 + pad).min(h));
    let mut out = Pixmap::new((x1 - x0) as u32, (y1 - y0) as u32)?;
    // one sample at (u, v): colour and normal filtered (bilinear), depth from the nearest pixel, like the shader's
    // three textures
    let samp = |u: f32, v: f32| -> ([f32; 4], [f32; 3], f32) {
        let (xf, yf) = (u * w as f32, v * h as f32);
        let x = (xf - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (yf - 0.5).clamp(0.0, (h - 1) as f32);
        let (xa, ya) = (x as usize, y as usize);
        let (xb, yb) = ((xa + 1).min(w - 1), (ya + 1).min(h - 1));
        let (fx, fy) = (x - xa as f32, y - ya as f32);
        let (i00, i10, i01, i11) = (ya * w + xa, ya * w + xb, yb * w + xa, yb * w + xb);
        let (w00, w10, w01, w11) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
        let (p, q, r, t) = (&b.col[i00], &b.col[i10], &b.col[i01], &b.col[i11]);
        let c = [0, 1, 2, 3].map(|k| p[k] * w00 + q[k] * w10 + r[k] * w01 + t[k] * w11);
        let (p, q, r, t) = (&b.nor[i00], &b.nor[i10], &b.nor[i01], &b.nor[i11]);
        let n = [0, 1, 2].map(|k| p[k] * w00 + q[k] * w10 + r[k] * w01 + t[k] * w11);
        let nx = (xf.max(0.0) as usize).min(w - 1);
        let ny = (yf.max(0.0) as usize).min(h - 1);
        (c, n, b.dep[ny * w + nx])
    };
    let (pxu, pxv) = (1.0 / w as f32, 1.0 / h as f32);
    let offs: [(f32, f32); 8] = std::array::from_fn(|i| {
        let a = i as f32 * 0.7854;
        let r = if i % 2 == 0 { 1.25 } else { 2.1 };
        (a.cos() * pxu * r, a.sin() * pxv * r)
    });
    // only pixels within 4 px of the figure can get colour or ink (the wobble moves less than 2 px, the furthest
    // neighbour is 2.1 px away)
    let (rw_, rh_) = (x1 - x0, y1 - y0);
    let r = 4usize;
    let mut hz = vec![false; rw_ * rh_];
    for y in 0..rh_ {
        let row = &b.col[(y0 + y) * w..(y0 + y + 1) * w];
        let mut last: isize = -100;
        for x in 0..rw_ + r {
            if x < rw_ && row[x0 + x][3] > 0.0 {
                last = x as isize;
            }
            // mark x - r if any opaque pixel in [x - 2r, x]
            if x >= r && (x as isize - last) as usize <= 2 * r {
                hz[y * rw_ + x - r] = true;
            }
        }
        for x in 0..r.min(rw_) {
            if (x0 + x..(x0 + x + r + 1).min(x1)).any(|xx| row[xx][3] > 0.0) {
                hz[y * rw_ + x] = true;
            }
        }
    }
    let mut occ = vec![false; rw_ * rh_];
    for x in 0..rw_ {
        let mut last: isize = -100;
        for y in 0..rh_ + r {
            if y < rh_ && hz[y * rw_ + x] {
                last = y as isize;
            }
            if y >= r && (y as isize - last) as usize <= 2 * r {
                occ[(y - r) * rw_ + x] = true;
            }
        }
        for y in 0..r.min(rh_) {
            if (y..(y + r + 1).min(rh_)).any(|yy| hz[yy * rw_ + x]) {
                occ[y * rw_ + x] = true;
            }
        }
    }
    let occ = &occ;
    let rows: Vec<usize> = (y0..y1).collect();
    let nth = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8);
    let chunk = rows.len().div_ceil(nth).max(1);
    let lines: Vec<(usize, Vec<[u8; 4]>)> = std::thread::scope(|sc| {
        let hs: Vec<_> = rows
            .chunks(chunk)
            .map(|rs| {
                let rs = rs.to_vec();
                sc.spawn(move || {
                    let mut res = vec![];
                    for gy in rs {
                        let mut line = vec![[0u8; 4]; x1 - x0];
                        for gx in x0..x1 {
                            if !occ[(gy - y0) * rw_ + gx - x0] {
                                continue;
                            }
                            let (fx, fy) = (gx as f32 + 0.5, gy as f32 + 0.5);
                            let (vu, vv) = (fx * pxu, fy * pxv);
                            let u = vu + (n2(fx / 17.6 + seed, fy / 17.6 + seed) - 0.5) * pxu * 2.4;
                            let v = vv + (n2(fx / 17.6 + seed + 37.0, fy / 17.6 + seed + 37.0) - 0.5) * pxv * 2.4;
                            let (c, n0, d0) = samp(u, v);
                            let l0 = lum([c[0], c[1], c[2]]);
                            let (mut dd, mut nn, mut ll, mut aa) = (0f32, 0f32, 0f32, c[3]);
                            for &(ou, ov) in &offs {
                                let (cc, nb, db) = samp(u + ou, v + ov);
                                dd = dd.max((db - d0).abs());
                                nn = nn.max(((nb[0] - n0[0]).powi(2) + (nb[1] - n0[1]).powi(2) + (nb[2] - n0[2]).powi(2)).sqrt());
                                ll = ll.max((lum([cc[0], cc[1], cc[2]]) - l0).abs());
                                aa = aa.max(cc[3]);
                            }
                            let e = (sstep(0.004, 0.012, dd) + sstep(0.55, 1.05, nn) * 0.9 + sstep(0.2, 0.42, ll) * 0.75).clamp(0.0, 1.0);
                            let al = c[3].max(e * aa);
                            if al <= 0.0 {
                                continue;
                            }
                            let lb = l0.max(0.0).powf(0.72);
                            let q = (lb * 5.0 + 0.5).floor() / 5.0 * 0.82 + 0.18;
                            let k = q / l0.max(0.03);
                            let mut col = [c[0] * k, c[1] * k, c[2] * k];
                            let lc = lum(col);
                            col = col.map(|x| (lc + (x - lc) * 1.04).clamp(0.0, 1.0));
                            let hfr = (fx + fy) / 4.5;
                            let ht = if hfr - hfr.floor() >= 0.5 { 1.0 } else { 0.0 } * if q >= 0.4 { 0.0 } else { 1.0 } * 0.22;
                            let gr = 0.93 + 0.11 * n2(fx * 0.6 + seed, fy * 0.6 + seed);
                            let ink = [0.09, 0.07, 0.13];
                            let col: [f32; 3] = std::array::from_fn(|i| {
                                let x = col[i] * (1.0 - ht) * gr;
                                x + (ink[i] - x) * e
                            });
                            // premultiplied, as the canvas keeps it
                            let al8 = (al.min(1.0) * 255.0).round();
                            line[gx - x0] = [
                                (col[0] * al * 255.0).round().min(al8) as u8,
                                (col[1] * al * 255.0).round().min(al8) as u8,
                                (col[2] * al * 255.0).round().min(al8) as u8,
                                al8 as u8,
                            ];
                        }
                        res.push((gy, line));
                    }
                    res
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let ow = x1 - x0;
    let data = out.data_mut();
    for (gy, line) in lines {
        // rows were counted from the bottom; the picture's first row is the top
        let row = y1 - 1 - gy;
        for (k, px) in line.into_iter().enumerate() {
            let i = (row * ow + k) * 4;
            data[i..i + 4].copy_from_slice(&px);
        }
    }
    Some((out, x0, h - y1))
}

fn bk(v: f64) -> usize {
    128usize.max(((v / 128.0).ceil() * 128.0) as usize)
}

/// one technician in the Hand-drawn style, feet at (x0, y0), sz tall, with the carried tile; the floor shadow first
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(c: &mut C2, ix: i64, j: &J, x0: f64, y0: f64, sz: f64, mem: &Mem, lk: &Look, tile: Option<Tl>, walk: Walk) -> bool {
    let Some(ms) = models() else { return false };
    let m = &ms[rb_of(ix)];
    c.fill_style(Color::from_rgba8(20, 14, 40, 102));
    c.begin();
    c.ellipse(x0, y0 + sz * 0.004, sz * 0.17, sz * 0.016, 0.0);
    c.fill();
    let h = m.h;
    let s = sz / h;
    let xo = x0 / s;
    let ps = pose(m, j, xo, walk);
    // render only the box round the figure, at most 1400 px across
    let (bw, bh) = (2.5 * sz, 1.75 * sz);
    let (bx, by) = ((x0 - 1.25 * sz).floor(), (y0 - 1.65 * sz).floor());
    let kq = (1400.0 / bw).min(1.0);
    let (rw, rh) = (bk(bw * kq), bk(bh * kq));
    let (cw, ch) = (rw as f64 / kq, rh as f64 / kq);
    let (left, right, top, bottom) = (bx / s, (bx + cw) / s, (y0 - by) / s, (y0 - by - ch) / s);
    let scr = |p: V3| -> [f32; 3] {
        [((p.x - left) / (right - left) * rw as f64) as f32, ((p.y - bottom) / (top - bottom) * rh as f64) as f32, ((700.0 - p.z - 10.0) / 1390.0) as f32]
    };
    let mut bf = Bufs::take(rw, rh);
    // skinning: each vertex moved by its bones (three.js's skinned mesh, bind mode "attached")
    let wm = ps.world(m);
    let bind_inv = m4_inv(&m.bind);
    let pre = m4_mul(&wm[m.mesh], &bind_inv);
    let bm: Vec<M4> = m.bones.iter().enumerate().map(|(i, &n)| m4_mul(&pre, &m4_mul(&m4_mul(&wm[n], &m.inv[i]), &m.bind))).collect();
    let nv = m.pos.len() / 3;
    let mut vp: Vec<[f32; 3]> = Vec::with_capacity(nv);
    let mut vn: Vec<[f32; 3]> = Vec::with_capacity(nv);
    for i in 0..nv {
        let (x, y, z) = (m.pos[i * 3] as f64, m.pos[i * 3 + 1] as f64, m.pos[i * 3 + 2] as f64);
        let (nx, ny, nz) = (m.nor[i * 3] as f64, m.nor[i * 3 + 1] as f64, m.nor[i * 3 + 2] as f64);
        let (mut p, mut n) = ([0.0f64; 3], [0.0f64; 3]);
        for k in 0..4 {
            let wgt = m.sw[i * 4 + k] as f64;
            if wgt == 0.0 {
                continue;
            }
            let a = &bm[m.si[i * 4 + k] as usize];
            p[0] += wgt * (a[0] * x + a[4] * y + a[8] * z + a[12]);
            p[1] += wgt * (a[1] * x + a[5] * y + a[9] * z + a[13]);
            p[2] += wgt * (a[2] * x + a[6] * y + a[10] * z + a[14]);
            n[0] += wgt * (a[0] * nx + a[4] * ny + a[8] * nz);
            n[1] += wgt * (a[1] * nx + a[5] * ny + a[9] * nz);
            n[2] += wgt * (a[2] * nx + a[6] * ny + a[10] * nz);
        }
        vp.push(scr(v3(p[0], p[1], p[2])));
        vn.push([n[0] as f32, n[1] as f32, n[2] as f32]);
    }
    // the materials: the vest repainted, the face in the crew member's skin colour, the hard hat in the hat colour
    let skin = hexc(if mem.skin.is_empty() { "#f1c27d" } else { &mem.skin }).map(|v| v * 255.0);
    let tint_head = [0, 1, 2].map(|i| ((skin[i] / [241.0, 194.0, 125.0][i]).min(1.0)).powf(2.2) as f32);
    let hat = hexc(&lk.hat).map(|v| srgb_lin(v) as f32);
    let mats: Vec<(Option<Arc<Tex>>, [f32; 3])> = m
        .mats
        .iter()
        .map(|(k, t)| match k {
            Mat::Body => (t.as_ref().map(|t| vest_tex(t, &lk.vest)), [1.0; 3]),
            Mat::Head => (t.clone(), tint_head),
            Mat::Helmet => (t.clone(), hat),
            Mat::Other => (t.clone(), [1.0; 3]),
        })
        .collect();
    for t in 0..m.tri_mat.len() {
        let (mt, col) = &mats[m.tri_mat[t] as usize];
        let ids = [t * 3, t * 3 + 1, t * 3 + 2];
        let uv = ids.map(|i| [m.uv[i * 2], m.uv[i * 2 + 1]]);
        let shade = |n: [f32; 3], uv: [f32; 2]| {
            let tx = mt.as_ref().map(|t| sample(t, uv[0], uv[1])).unwrap_or([1.0; 3]);
            lambert(n, [tx[0] * col[0], tx[1] * col[1], tx[2] * col[2]])
        };
        bf.tri(ids.map(|i| vp[i]), ids.map(|i| vn[i]), uv, &shade);
    }
    // the carried tile: a box with its back bars, like today's
    if let Some(tl) = tile {
        let tc = v3(xo + tl.c.x * h, tl.c.y * h, tl.c.z * h);
        let gq = Q { x: 0.0, y: ((tl.yaw + std::f64::consts::PI) / 2.0).sin(), z: 0.0, w: ((tl.yaw + std::f64::consts::PI) / 2.0).cos() };
        let gs = v3(tl.tw * tl.s / s, tl.th * tl.s / s, 0.13 * tl.tw.min(tl.th) * tl.s / s);
        let lam = |hx: &str| hexc(hx).map(|v| srgb_lin(v) as f32);
        let face = [lam("#4a525c"), lam("#4a525c"), lam("#6a7480"), lam("#4a525c"), lam("#232a33"), lam("#3a424c")];
        let mut boxm = |cen: V3, dim: V3, cols: [[f32; 3]; 6]| {
            // the six faces of a box (+x, -x, +y, -y, +z, -z), in the tile's frame, then placed
            let fs: [(V3, V3, V3); 6] = [
                (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0)),
                (v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)),
                (v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)),
                (v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)),
                (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
                (v3(0.0, 0.0, -1.0), v3(-1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
            ];
            for (fi, (nrm, uu, vv)) in fs.iter().enumerate() {
                let corner = |a: f64, b2: f64| {
                    let l = add(add(mul(*nrm, 0.5), mul(*uu, a * 0.5)), mul(*vv, b2 * 0.5));
                    let l = v3(cen.x + l.x * dim.x, cen.y + l.y * dim.y, cen.z + l.z * dim.z);
                    let l = v3(l.x * gs.x, l.y * gs.y, l.z * gs.z);
                    scr(add(tc, gq.rot(l)))
                };
                let wn = norm(gq.rot(v3(nrm.x / gs.x.max(1e-9), nrm.y / gs.y.max(1e-9), nrm.z / gs.z.max(1e-9))));
                let n3 = [wn.x as f32, wn.y as f32, wn.z as f32];
                let (p00, p10, p11, p01) = (corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0));
                let cc = cols[fi];
                let sh = move |n: [f32; 3], _: [f32; 2]| lambert(n, cc);
                bf.tri([p00, p10, p11], [n3; 3], [[0.0; 2]; 3], &sh);
                bf.tri([p00, p11, p01], [n3; 3], [[0.0; 2]; 3], &sh);
            }
        };
        boxm(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0), face);
        let bar = lam("#15181c");
        boxm(v3(0.0, 0.3, -0.5), v3(0.6, 0.04, 0.3), [bar; 6]);
        boxm(v3(0.0, -0.3, -0.5), v3(0.6, 0.04, 0.3), [bar; 6]);
        let bx2 = lam("#1d2228");
        boxm(v3(0.0, 0.0, -0.5), v3(0.36, 0.2, 0.25), [bx2; 6]);
    }
    let seed = ((T.with(|x| x.get()) * 9.0).floor() * 7.31) as f32;
    let pic = ink(&bf, seed);
    bf.give();
    if let Some((pic, px, py)) = pic {
        let k = 1.0 / kq;
        c.image_alpha(&pic, bx + px as f64 * k, by + py as f64 * k, pic.width() as f64 * k, pic.height() as f64 * k, 1.0, true);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loads() {
        let m = models().expect("the Rocketbox models load");
        assert_eq!(m.len(), 2);
        for x in m {
            assert!(x.h > 150.0 && x.h < 220.0, "height {}", x.h);
            assert!(x.k.hip > 0.4 && x.k.hip < 0.6, "hip {}", x.k.hip);
            assert!(x.stride.abs() > 10.0);
            assert!(x.mats.iter().all(|m| m.1.is_some()));
        }
    }
    #[test]
    fn rotations() {
        let q = Q::yxz(0.3, 1.1);
        let back = Q::of_mat({
            let x = q.rot(v3(1.0, 0.0, 0.0));
            let y = q.rot(v3(0.0, 1.0, 0.0));
            let z = q.rot(v3(0.0, 0.0, 1.0));
            [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]]
        });
        let d = (q.x * back.x + q.y * back.y + q.z * back.z + q.w * back.w).abs();
        assert!((d - 1.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod bench {
    #[test]
    #[ignore]
    fn speed() {
        use crate::cx::{solve, Po};
        let ms = super::models().unwrap();
        let mut pm = tiny_skia::Pixmap::new(1200, 1200).unwrap();
        let lk = crate::crew::Look { hat: "#ffffff".into(), vest: "#ff6a00".into(), logo: String::new(), logo_img: None, cd: false };
        let mem = crate::crew::Mem { name: String::new(), skin: "#e0ac69".into(), face: None, hair: "#2b1d14".into() };
        for sz in [300.0, 700.0] {
            let o = Po { k: Some(ms[0].k), step: 0.3, phi: 1.0, ..Default::default() };
            let j = solve(&o);
            let t = std::time::Instant::now();
            for _ in 0..10 {
                let mut c = crate::c2d::C2::new(&mut pm);
                super::draw(&mut c, 0, &j, 600.0, 1100.0, sz, &mem, &lk, None, Some((1.0, 0.5)));
            }
            eprintln!("size {sz}: {:?} per figure", t.elapsed() / 10);
        }
    }
}
