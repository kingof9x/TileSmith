//! The Backlit and Pixel technicians (Technicians › Character style), ported from CX in index.html: a 3D skeleton
//! worked out for each moment (solve), drawn as torso cross-sections, capsule limbs, head and hard hat (draw_fig),
//! then either as a dark figure with a rim of wall light (Backlit) or as pixel art with an ink outline (Pixel).
//! The Pixel look follows pixelfx (MIT licence, github.com/patch-gg/pixelfx).
use crate::build::{Ph, D, WS};
use crate::c2d::{col, C2};
use crate::crew::{Look, Mem, Wall};
use std::f64::consts::{PI, TAU};
use tiny_skia::Pixmap;

// ---------- vectors: x along the wall, y up, z out of the wall towards the audience. 1 = the technician's height.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
pub(crate) fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}
pub(crate) fn add(a: V3, b: V3) -> V3 {
    v3(a.x + b.x, a.y + b.y, a.z + b.z)
}
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    v3(a.x - b.x, a.y - b.y, a.z - b.z)
}
pub(crate) fn mul(a: V3, k: f64) -> V3 {
    v3(a.x * k, a.y * k, a.z * k)
}
fn dot(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
fn len(a: V3) -> f64 {
    (a.x * a.x + a.y * a.y + a.z * a.z).sqrt()
}
pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
pub(crate) fn lerp3(a: V3, b: V3, t: f64) -> V3 {
    v3(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t))
}
pub(crate) fn cl(v: f64, a: f64, b: f64) -> f64 {
    a.max(b.min(v))
}
pub(crate) fn ss(q: f64) -> f64 {
    let q = cl(q, 0.0, 1.0);
    q * q * (3.0 - 2.0 * q)
}
pub(crate) fn ang_l(a: f64, b: f64, t: f64) -> f64 {
    let mut d = (b - a) % TAU;
    if d > PI {
        d -= TAU;
    }
    if d < -PI {
        d += TAU;
    }
    a + d * t
}
/// yaw 0 faces the audience, +90 deg faces along +x, 180 deg faces the wall. loc(forward, up, right-hand side)
pub(crate) fn loc(f: f64, y: f64, s: f64, psi: f64) -> V3 {
    v3(
        f * psi.sin() - s * psi.cos(),
        y,
        f * psi.cos() + s * psi.sin(),
    )
}
pub(crate) fn carry_at(psi: f64) -> V3 {
    loc(0.215, 0.645, 0.0, psi)
}
pub(crate) const ZW: f64 = -0.23;
pub(crate) fn cr_f(y: f64) -> f64 {
    cl((0.56 - y) * 0.85, 0.0, 0.3)
}
/// two hand targets and how strongly each holds
pub(crate) type Hands = [(V3, f64); 2];
/// rpHands(): where the two hands grip a carried tile (its left and right edges, slightly pulled in)
#[allow(clippy::too_many_arguments)]
pub(crate) fn rp_hands(
    tc: V3,
    yaw: f64,
    sc: f64,
    cr: f64,
    hw: f64,
    hh: f64,
    w0: f64,
    w1: f64,
) -> Hands {
    let g = (hw * sc - 0.012).min(0.165);
    let gy = cl(0.78 - cr - tc.y, -(hh * sc - 0.03), hh * sc - 0.03) * 0.8;
    let rt = loc(0.0, 0.0, 1.0, yaw);
    let pull = loc(0.02, 0.0, 0.0, yaw + PI);
    let up = add(v3(0.0, gy, 0.0), pull);
    [
        (add(add(tc, mul(rt, -g)), up), w0),
        (add(add(tc, mul(rt, g)), up), w1),
    ]
}

/// ik(): two-bone inverse kinematics: where the elbow (or knee) goes so a limb of lengths l1 and l2 from s reaches t,
/// bending towards the pole direction; a target out of reach is pulled in. Returns (joint, end).
pub(crate) fn ik(s: V3, t: V3, l1: f64, l2: f64, pole: V3) -> (V3, V3) {
    let mut d = sub(t, s);
    let mut l = len(d);
    let mx = (l1 + l2) * 0.999;
    if l > mx {
        d = mul(d, mx / l);
        l = mx;
    }
    l = l.max((l1 - l2).abs() + 1e-4);
    let dl = len(d);
    let u = mul(d, 1.0 / if dl != 0.0 { dl } else { 1.0 });
    let a = (l1 * l1 - l2 * l2 + l * l) / (2.0 * l);
    let h = (l1 * l1 - a * a).max(0.0).sqrt();
    let mut pp = sub(pole, mul(u, dot(pole, u)));
    let pl = len(pp);
    pp = if pl > 1e-5 {
        mul(pp, 1.0 / pl)
    } else {
        v3(0.0, 0.0, 0.0)
    };
    (add(s, add(mul(u, a), mul(pp, h))), add(s, mul(u, l)))
}

/// each crew member gets a slightly different body: height, shoulders, hips, hair
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bd {
    pub h: f64,
    pub w: f64,
    pub hip: f64,
    pub pony: bool,
}
const BUILDS: [Bd; 6] = [
    Bd {
        h: 1.0,
        w: 1.04,
        hip: 1.0,
        pony: false,
    },
    Bd {
        h: 0.94,
        w: 0.9,
        hip: 1.04,
        pony: true,
    },
    Bd {
        h: 1.02,
        w: 1.0,
        hip: 0.98,
        pony: false,
    },
    Bd {
        h: 0.97,
        w: 0.96,
        hip: 1.0,
        pony: false,
    },
    Bd {
        h: 0.92,
        w: 0.88,
        hip: 1.05,
        pony: true,
    },
    Bd {
        h: 1.04,
        w: 1.08,
        hip: 1.0,
        pony: false,
    },
];
pub(crate) fn bd_of(i: i64) -> Bd {
    BUILDS[i.rem_euclid(BUILDS.len() as i64) as usize]
}
/// the skeleton's lengths and widths (1 = the technician's height). The Hand-drawn crew uses its 3D model's own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct K {
    pub ua: f64,
    pub fa: f64,
    pub th: f64,
    pub sh: f64,
    pub hip: f64,
    pub ank: f64,
    pub sp: f64,
    pub shw: f64,
    pub hipw: f64,
}
pub(crate) const K0: K = K { ua: 0.165, fa: 0.15, th: 0.245, sh: 0.245, hip: 0.53, ank: 0.04, sp: 0.285, shw: 0.118, hipw: 0.052 };

/// a pose description for solve(): facing, walk phase and step length, crouch, lean, hand targets, body build
#[derive(Clone, Copy, Debug)]
pub(crate) struct Po {
    pub psi: f64,
    pub phi: f64,
    pub step: f64,
    pub lift: f64,
    pub amp: f64,
    pub crouch: f64,
    pub lean: f64,
    pub spread: f64,
    pub head_pitch: f64,
    pub head_yaw: f64,
    pub hands: Option<Hands>,
    pub bd: Bd,
    /// the skeleton's proportions (None = the standard ones)
    pub k: Option<K>,
}
impl Default for Po {
    fn default() -> Po {
        Po {
            psi: 0.0,
            phi: 0.0,
            step: 0.0,
            lift: 1.0,
            amp: 0.0,
            crouch: 0.0,
            lean: 0.0,
            spread: 0.0,
            head_pitch: 0.0,
            head_yaw: 0.0,
            hands: None,
            bd: BUILDS[0],
            k: None,
        }
    }
}

/// every joint of a technician at one moment
pub(crate) struct J {
    pub(crate) bd: Bd,
    pub(crate) p: V3,
    pub(crate) sp: V3,
    pub(crate) yaw_p: f64,
    pub(crate) yaw_c: f64,
    pub(crate) yaw_h: f64,
    pub(crate) hp: f64,
    pub(crate) hc: V3,
    pub(crate) hip: [V3; 2],
    pub(crate) kn: [V3; 2],
    pub(crate) an: [V3; 2],
    pub(crate) heel: [V3; 2],
    pub(crate) toe: [V3; 2],
    pub(crate) sh: [V3; 2],
    pub(crate) el: [V3; 2],
    pub(crate) wr: [V3; 2],
    pub(crate) hd: [V3; 2],
    pub(crate) psi: f64,
    pub(crate) lean: f64,
    /// each foot's facing and pitch, and how strongly each hand holds its target (the Hand-drawn crew)
    pub(crate) fy: [f64; 2],
    pub(crate) fp: [f64; 2],
    pub(crate) grip: [f64; 2],
}

/// solve(o): the skeleton for one moment: feet planted for 60 % of the walk cycle, hips and spine, then arms and legs
pub(crate) fn solve(o: &Po) -> J {
    let k = o.k.unwrap_or(K0);
    let (ua, fa, th, sh_l) = (k.ua, k.fa, k.th, k.sh);
    let leg = th + sh_l - 0.002;
    let (psi, phi, l, lift, amp, cr, lean, spread, bd) = (
        o.psi, o.phi, o.step, o.lift, o.amp, o.crouch, o.lean, o.spread, o.bd,
    );
    let wk = (l / 0.2).min(1.0);
    let a0 = 0.55 * l;
    let pf = (l / 0.3).min(1.0);
    // feet: on the ground for 60 % of the cycle (so they never slide), then swing forward
    let foot = |c: f64| -> (f64, f64, f64) {
        let c = c.rem_euclid(1.0);
        let (mut f, mut y, mut p);
        y = 0.0;
        p = 0.0;
        if c < 0.6 {
            let u = c / 0.6;
            f = a0 - 1.2 * l * u;
            if u < 0.12 {
                p = -0.3 * (1.0 - u / 0.12) * pf;
            }
            if u > 0.7 {
                let q = (u - 0.7) / 0.3;
                p = 0.75 * q * q * pf;
                y = 0.03 * q * q * pf;
            }
        } else {
            let u = (c - 0.6) / 0.4;
            let e = 0.5 - 0.5 * (PI * u).cos();
            f = a0 - 1.2 * l + 1.2 * l * e;
            y = lift * ((0.03 + 0.14 * l) * (PI * u).sin() + (1.0 - u) * (1.0 - u) * 0.03 * pf);
            p = (0.75 * (1.0 - u).powi(3) - 0.3 * u * u * u) * pf * lift.max(0.0);
        }
        let _ = &mut f;
        (f, y, p)
    };
    let ft = [foot(phi / TAU), foot(phi / TAU + 0.5)];
    let ds = (k.hip - (k.ank + (leg * leg - a0 * a0).max(0.0).sqrt() * 0.99)).max(0.0);
    let hip_y = k.hip - cr - (0.004 + ds * (0.5 + 0.5 * (2.0 * phi).cos())) * wk;
    let sway = -0.016 * (phi - 0.1 * PI).sin() * wk;
    let tp = 0.13 * (phi - PI).cos() * wk;
    let tc = -0.1 * (phi - PI).cos() * wk * if o.hands.is_some() { 0.3 } else { 1.0 };
    let p = loc(-cr * 0.55, hip_y, sway, psi);
    let sp = loc(lean.sin(), lean.cos(), 0.0, psi);
    let (yaw_p, yaw_c) = (psi + tp, psi + tc);
    let c = add(p, mul(sp, k.sp));
    let n = add(p, mul(sp, k.sp + 0.04));
    let hp = o.head_pitch;
    let yaw_h = psi + o.head_yaw;
    let hc = add(
        add(n, mul(sp, 0.045)),
        add(
            v3(0.0, 0.03 - hp.abs() * 0.012, 0.0),
            loc(0.01 - hp * 0.035, 0.0, 0.0, yaw_h),
        ),
    );
    let z = v3(0.0, 0.0, 0.0);
    let mut j = J {
        bd,
        p,
        sp,
        yaw_p,
        yaw_c,
        yaw_h,
        hp,
        hc,
        hip: [z; 2],
        kn: [z; 2],
        an: [z; 2],
        heel: [z; 2],
        toe: [z; 2],
        sh: [z; 2],
        el: [z; 2],
        wr: [z; 2],
        hd: [z; 2],
        psi,
        lean,
        fy: [0.0; 2],
        fp: [0.0; 2],
        grip: [0.0; 2],
    };
    for i in 0..2 {
        let s = if i == 1 { 1.0 } else { -1.0 };
        let (ff, fy0, fp) = ft[i];
        let fy = psi - s * 0.14;
        let (cp, sn) = (fp.cos(), fp.sin());
        let mut a = loc(
            ff,
            (k.ank + fy0)
                .max(-(-0.115 * sn - 0.04 * cp))
                .max(-(0.035 * sn - 0.04 * cp)),
            s * (0.045 * bd.hip + spread),
            psi,
        );
        let h = add(p, loc(0.0, 0.0, s * k.hipw * bd.hip, yaw_p));
        let d = sub(a, h);
        let dl = len(d);
        if dl > leg {
            a = add(h, mul(d, leg / dl));
        }
        let (kn, _) = ik(h, a, th, sh_l, loc(1.0, 0.1, s * 0.18, psi));
        j.hip[i] = h;
        j.kn[i] = kn;
        j.an[i] = a;
        let pt = |u: f64, v: f64| {
            add(
                a,
                add(
                    mul(loc(1.0, 0.0, 0.0, fy), u * cp + v * sn),
                    v3(0.0, -u * sn + v * cp, 0.0),
                ),
            )
        };
        j.fy[i] = fy;
        j.fp[i] = fp;
        j.heel[i] = pt(-0.035, -0.04);
        j.toe[i] = pt(0.115, -0.04);
        // arms: swing opposite the legs, or reach for a target
        let sh = add(
            add(c, mul(sp, -0.012)),
            loc(0.0, 0.0, s * k.shw * bd.w, yaw_c),
        );
        let sw = (phi - PI).cos() * wk * amp * -s;
        let aa = 0.42 * sw + lean * 0.3;
        let e = 0.2 + 0.3 * sw.max(0.0) + 0.12 * wk * amp;
        let el = add(
            sh,
            mul(
                loc(aa.sin(), -aa.cos(), s * 0.1, yaw_c),
                ua / (1.0f64).hypot(0.1),
            ),
        );
        let wr0 = add(
            el,
            mul(loc((aa + e).sin(), -(aa + e).cos(), s * 0.02, yaw_c), fa),
        );
        let (mut el2, mut wr) = (el, wr0);
        if let Some(ht) = o.hands.map(|h| h[i]) {
            j.grip[i] = ht.1;
            if ht.1 > 0.0 {
                let t2 = lerp3(wr0, ht.0, ht.1);
                let q = ik(sh, t2, ua, fa, loc(-0.5, -1.0, s * 0.7, yaw_c));
                el2 = q.0;
                wr = q.1;
            }
        }
        j.sh[i] = sh;
        j.el[i] = el2;
        j.wr[i] = wr;
        let fd = sub(wr, el2);
        let fl = len(fd);
        j.hd[i] = add(wr, mul(fd, 0.07 / if fl != 0.0 { fl } else { 1.0 }));
    }
    j
}

// ---------- colours
fn rgb3(h: &str) -> [f64; 3] {
    let c = crate::rgb(h);
    [
        c.red() as f64 * 255.0,
        c.green() as f64 * 255.0,
        c.blue() as f64 * 255.0,
    ]
    .map(|v| v.round())
}
fn mix(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (rgb3(a), rgb3(b));
    let v: Vec<String> = (0..3)
        .map(|i| {
            format!(
                "{:02x}",
                (x[i] + (y[i] - x[i]) * t).round().clamp(0.0, 255.0) as u8
            )
        })
        .collect();
    format!("#{}", v.concat())
}

/// the colours a figure is drawn in
struct Pal {
    skin: String,
    hair: String,
    shirt: String,
    pants: String,
    boot: String,
    sole: String,
    glove: String,
    vest: String,
    hat: String,
    band: String,
    logo: String,
    tag_bg: String,
    tag_tx: String,
}
/// palette(): Backlit, the figure in stage-light colours
fn palette(m: &Mem, lk: &Look) -> Pal {
    let t = |c: &str, k: f64| mix(c, "#05070a", k);
    Pal {
        skin: t(&m.skin, 0.74),
        hair: t(&m.hair, 0.6),
        shirt: t("#3d4756", 0.86),
        pants: t("#262d3a", 0.84),
        boot: t("#6a4a2c", 0.86),
        sole: "#030405".into(),
        glove: t("#aeb4bb", 0.78),
        vest: t(&lk.vest, 0.62),
        hat: t(&lk.hat, 0.5),
        band: "#f2f8ff".into(),
        logo: "rgba(235,245,255,.82)".into(),
        tag_bg: "#39424c".into(),
        tag_tx: "#0a0d10".into(),
    }
}
/// pxPal(): Pixel, the figure in its own colours
fn px_pal(m: &Mem, lk: &Look) -> Pal {
    Pal {
        skin: m.skin.clone(),
        hair: m.hair.clone(),
        shirt: "#52638a".into(),
        pants: "#363f58".into(),
        boot: "#6a4a2c".into(),
        sole: "#1a1208".into(),
        glove: "#c9ced4".into(),
        vest: lk.vest.clone(),
        hat: lk.hat.clone(),
        band: "#f2f8ff".into(),
        logo: "rgba(255,255,255,.9)".into(),
        tag_bg: "#39424c".into(),
        tag_tx: "#0a0d10".into(),
    }
}

/// limb(): a capsule from point a (radius ra) to point b (radius rb)
fn limb(c: &mut C2, a: (f64, f64), b: (f64, f64), ra: f64, rb: f64, cl_: &str) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dy);
    let g = dy.atan2(dx);
    c.begin();
    if l < 0.01 {
        c.circle(a.0, a.1, ra.max(rb));
    } else {
        c.arc(a.0, a.1, ra, g + PI / 2.0, g + 1.5 * PI);
        c.arc(b.0, b.1, rb, g - PI / 2.0, g + PI / 2.0);
    }
    c.close();
    c.fill_style(col(cl_));
    c.fill();
}

/// drawTile2(): the carried tile, a box seen from any side (flat: dark, for Backlit and the Pixel figure)
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tile2(c: &mut C2, cx: f64, cy: f64, tw: f64, th: f64, yaw: f64, flat: bool) {
    let (wx, wz, nx, nz) = (-yaw.cos(), yaw.sin(), -yaw.sin(), -yaw.cos());
    let d = 0.13 * tw.min(th);
    let fw = tw * wx.abs();
    let sw = d * nx.abs();
    let front = nz > 0.0;
    let fx = cx + if front { 1.0 } else { -1.0 } * nx * d / 2.0;
    let sxc = cx + if wz >= 0.0 { 1.0 } else { -1.0 } * wx * tw / 2.0;
    let y = cy - th / 2.0;
    let k = tw.min(th) / 192.0;
    let fill = |c: &mut C2, s: &str, x: f64, y: f64, w: f64, h: f64| {
        c.fill_style(col(s));
        c.fill_rect(x, y, w, h);
    };
    if sw > 0.6 {
        fill(
            c,
            if flat { "#07090c" } else { "#3b424b" },
            sxc - sw / 2.0,
            y,
            sw,
            th,
        );
        if !flat {
            fill(c, "#596370", sxc - sw / 2.0, y, sw, 3.0 * k);
            fill(c, "#e8c11c", sxc - sw / 2.0, y + th * 0.2, sw, 5.0 * k);
            fill(
                c,
                "#e8c11c",
                sxc - sw / 2.0,
                y + th * 0.8 - 5.0 * k,
                sw,
                5.0 * k,
            );
        }
    }
    if fw > 0.6 {
        let x = fx - fw / 2.0;
        if front {
            fill(c, if flat { "#090c10" } else { "#171c23" }, x, y, fw, th);
            if !flat {
                c.stroke_style(col("rgba(255,255,255,.05)"));
                c.line_width(1.0);
                for i in 1..4 {
                    let f = i as f64 / 4.0;
                    c.begin();
                    c.move_to(x + fw * f, y);
                    c.line_to(x + fw * f, y + th);
                    c.move_to(x, y + th * f);
                    c.line_to(x + fw, y + th * f);
                    c.stroke();
                }
            }
            c.stroke_style(col(if flat { "#232b33" } else { "#8ea0b0" }));
            c.line_width((2.0 * k).max(1.0));
            c.stroke_rect(x, y, fw, th);
        } else {
            fill(c, if flat { "#07090c" } else { "#2b3139" }, x, y, fw, th);
            if !flat {
                c.stroke_style(col("#48525d"));
                c.line_width((5.0 * k).max(1.0));
                c.stroke_rect(x + fw * 0.1, y + th * 0.1, fw * 0.8, th * 0.8);
                c.begin();
                c.move_to(x + fw * 0.1, y + th * 0.1);
                c.line_to(x + fw * 0.9, y + th * 0.9);
                c.move_to(x + fw * 0.9, y + th * 0.1);
                c.line_to(x + fw * 0.1, y + th * 0.9);
                c.stroke();
                fill(
                    c,
                    "#14181d",
                    x + fw * 0.32,
                    y + th * 0.4,
                    fw * 0.36,
                    th * 0.2,
                );
                fill(c, "#0b0d10", x + fw * 0.2, y + th * 0.2, fw * 0.6, 6.0 * k);
                fill(
                    c,
                    "#0b0d10",
                    x + fw * 0.2,
                    y + th * 0.8 - 6.0 * k,
                    fw * 0.6,
                    6.0 * k,
                );
            }
            c.stroke_style(col(if flat { "#1a2026" } else { "#6f7c88" }));
            c.line_width((2.0 * k).max(1.0));
            c.stroke_rect(x, y, fw, th);
        }
    }
}

/// the carried tile: centre (in figure units), facing, scale and size in pixels
#[derive(Clone, Copy)]
pub(crate) struct Tl {
    pub c: V3,
    pub yaw: f64,
    pub s: f64,
    pub tw: f64,
    pub th: f64,
}

const TOR: [[f64; 3]; 8] = [
    [-0.14, 0.07, 0.07],
    [-0.03, 0.094, 0.078],
    [0.22, 0.082, 0.066],
    [0.5, 0.093, 0.072],
    [0.8, 0.108, 0.075],
    [0.97, 0.118, 0.062],
    [1.07, 0.085, 0.05],
    [1.14, 0.036, 0.036],
];

/// drawFig(): the figure from skeleton j with its feet at (x0, y0), sz tall: torso cross-sections, limbs, head and
/// hands, sorted back to front, with the carried tile between the hands
#[allow(clippy::too_many_arguments)]
fn draw_fig(
    c: &mut C2,
    j: &J,
    x0: f64,
    y0: f64,
    sz: f64,
    m: &Mem,
    lk: &Look,
    pal: &Pal,
    tile: Option<Tl>,
) {
    let pp = |v: V3| (x0 + v.x * sz, y0 - v.y * sz);
    let bd = j.bd;
    let u = |k: f64| k * sz;
    struct Lev {
        a: f64,
        b: f64,
        yaw: f64,
        c: V3,
    }
    let lev = |t: f64| -> Lev {
        let mut i = 0;
        while i < TOR.len() - 2 && t > TOR[i + 1][0] {
            i += 1;
        }
        let (a, b) = (TOR[i], TOR[i + 1]);
        let f = cl((t - a[0]) / (b[0] - a[0]), 0.0, 1.0);
        let sc = if t > 0.4 {
            bd.w
        } else {
            lerp(bd.hip, bd.w, cl(t / 0.4, 0.0, 1.0))
        };
        Lev {
            a: lerp(a[1], b[1], f) * sc,
            b: lerp(a[2], b[2], f),
            yaw: lerp(j.yaw_p, j.yaw_c, cl(t, 0.0, 1.0)),
            c: add(j.p, mul(j.sp, t * 0.285)),
        }
    };
    let ext = |t: f64, g: f64| -> (f64, f64, f64) {
        let l = lev(t);
        let w = (l.a * l.yaw.cos()).hypot(l.b * l.yaw.sin()) + g;
        let p = pp(l.c);
        (p.0 - w * sz, p.0 + w * sz, p.1)
    };
    // a point on the torso surface at height t, angle al round it, and how much it faces the audience
    let surf = |t: f64, al: f64, g: f64| -> (f64, f64, f64) {
        let l = lev(t);
        let (sa, ca) = (al.sin(), al.cos());
        let o = add(
            loc(0.0, 0.0, (l.a + g) * sa, l.yaw),
            loc((l.b + g) * ca, 0.0, 0.0, l.yaw),
        );
        let (nx, nf) = (sa / l.a, ca / l.b);
        let nl = nx.hypot(nf);
        let nz = (nx * l.yaw.sin() + nf * l.yaw.cos()) / nl;
        let p = pp(add(l.c, o));
        (p.0, p.1, nz)
    };
    let shape = |c: &mut C2, ts: &[f64], g: f64| {
        let e: Vec<_> = ts.iter().map(|&t| ext(t, g)).collect();
        c.begin();
        c.move_to(e[0].0, e[0].2);
        for q in &e[1..] {
            c.line_to(q.0, q.2);
        }
        for q in e.iter().rev() {
            c.line_to(q.1, q.2);
        }
        c.close();
    };
    type Part<'a> = (f64, Box<dyn Fn(&mut C2) + 'a>);
    let mut parts: Vec<Part> = vec![];
    for i in 0..2 {
        let (h, k, a, he, to) = (
            pp(j.hip[i]),
            pp(j.kn[i]),
            pp(j.an[i]),
            pp(j.heel[i]),
            pp(j.toe[i]),
        );
        let z = (j.hip[i].z + j.kn[i].z + j.an[i].z) / 3.0 - 0.02;
        parts.push((
            z,
            Box::new(move |c: &mut C2| {
                let up = (
                    (a.0 * 1.2 + he.0 * 0.8) / 2.0,
                    (a.1 + he.1) / 2.0 + u(0.004),
                );
                let tc = (lerp(he.0, to.0, 0.86), lerp(he.1, to.1, 0.86) - u(0.02));
                limb(c, (he.0, he.1 - u(0.016)), tc, u(0.03), u(0.024), &pal.boot);
                limb(c, a, up, u(0.034), u(0.032), &pal.boot);
                c.stroke_style(col(&pal.sole));
                c.line_width(u(0.013));
                c.round_caps(true);
                c.begin();
                c.move_to(he.0, he.1 - u(0.004));
                c.line_to(to.0, to.1 - u(0.004));
                c.stroke();
                c.round_caps(false);
                limb(c, k, a, u(0.05), u(0.038), &pal.pants);
                limb(c, h, k, u(0.07 * bd.hip), u(0.052), &pal.pants);
            }),
        ));
    }
    for i in 0..2 {
        let (sh, e, wr, hd) = (pp(j.sh[i]), pp(j.el[i]), pp(j.wr[i]), pp(j.hd[i]));
        let sl = (lerp(sh.0, e.0, 0.6), lerp(sh.1, e.1, 0.6));
        let z = (j.sh[i].z + j.el[i].z * 1.5 + j.wr[i].z * 1.5) / 4.0
            + if j.wr[i].z > j.p.z { 0.03 } else { -0.03 };
        parts.push((
            z,
            Box::new(move |c: &mut C2| {
                limb(c, e, wr, u(0.037), u(0.029), &pal.skin);
                limb(c, sh, e, u(0.043), u(0.038), &pal.skin);
                limb(c, sh, sl, u(0.05), u(0.046), &pal.shirt);
                limb(c, wr, hd, u(0.031), u(0.025), &pal.glove);
            }),
        ));
    }
    parts.push((
        j.p.z,
        Box::new(|c: &mut C2| {
            shape(c, &[-0.14, -0.03, 0.1, 0.22, 0.3], 0.0);
            c.fill_style(col(&pal.pants));
            c.fill();
            shape(c, &[0.2, 0.5, 0.8, 0.97, 1.07, 1.14], 0.0);
            c.fill_style(col(&pal.shirt));
            c.fill();
            let (b0, b1) = (ext(0.2, 0.0), ext(0.26, 0.0));
            c.fill_style(col(&pal.pants));
            c.begin();
            c.move_to(b0.0, b0.2);
            c.line_to(b0.1, b0.2);
            c.line_to(b1.1, b1.2);
            c.line_to(b1.0, b1.2);
            c.fill();
            // hi-vis vest with its reflective tape
            shape(c, &[0.27, 0.5, 0.8, 0.97, 1.05], 0.007);
            c.fill_style(col(&pal.vest));
            c.fill();
            c.save();
            c.clip();
            let band = |c: &mut C2, t0: f64, t1: f64| {
                let (a, b) = (ext(t0, 0.01), ext(t1, 0.01));
                c.begin();
                c.move_to(a.0, a.2);
                c.line_to(a.1, a.2);
                c.line_to(b.1, b.2);
                c.line_to(b.0, b.2);
                c.close();
                c.fill_style(col(&pal.band));
                c.fill();
            };
            band(c, 0.33, 0.4);
            band(c, 0.47, 0.54);
            for al in [0.7, -0.7, PI - 0.7, PI + 0.7] {
                let pts: Vec<_> = (0..=6)
                    .map(|k| surf(0.54 + k as f64 * 0.085, al, 0.008))
                    .collect();
                let nzs = pts.iter().map(|q| q.2).sum::<f64>() / 7.0;
                if nzs < 0.06 {
                    continue;
                }
                c.stroke_style(col(&pal.band));
                c.line_width(u(0.026) * nzs.max(0.3));
                c.begin();
                for (k, q) in pts.iter().enumerate() {
                    if k == 0 {
                        c.move_to(q.0, q.1);
                    } else {
                        c.line_to(q.0, q.1);
                    }
                }
                c.stroke();
            }
            let fr = surf(0.9, 0.0, 0.008);
            if fr.2 > 0.1 {
                let (f2, f3) = (surf(1.06, 0.0, 0.008), surf(0.3, 0.0, 0.008));
                let wv = u(0.034) * fr.2;
                c.fill_style(col(&pal.shirt));
                c.begin();
                c.move_to(f2.0 - wv, f2.1);
                c.line_to(f2.0 + wv, f2.1);
                c.line_to(fr.0, fr.1 + u(0.035));
                c.fill();
                c.stroke_style(col("#020304"));
                c.line_width(u(0.005).max(1.0));
                c.begin();
                c.move_to(fr.0, fr.1 + u(0.03));
                c.line_to(f3.0, f3.1);
                c.stroke();
            }
            // logo on the back (the Vest logo text or the uploaded logo)
            let bk = surf(0.74, PI, 0.008);
            if bk.2 > 0.15 {
                c.save();
                c.translate(bk.0, bk.1);
                c.scale(bk.2, 1.0);
                let mw = u(0.128 * bd.w);
                if let Some(im) = lk.logo_img.as_ref().filter(|i| i.width() > 0) {
                    let (iw, ih) = (im.width() as f64, im.height() as f64);
                    let k = (mw / iw).min(u(0.075) / ih);
                    c.image_alpha(im, -iw * k / 2.0, -ih * k / 2.0, iw * k, ih * k, 0.75, true);
                } else if !lk.logo.is_empty() {
                    c.fill_style(col(&pal.logo));
                    let fs = u(0.04);
                    let w0 = crate::text::width_in(crate::text::Face::Bold, &lk.logo, fs);
                    let fs = if w0 > mw { fs * mw / w0 } else { fs };
                    c.text_mid(&lk.logo, 0.0, 0.0, fs, None);
                }
                c.restore();
            }
            c.restore();
            // name tag on a lanyard (Crew details)
            if lk.cd && !m.name.is_empty() {
                let tg = surf(0.69, -0.5, 0.012);
                if tg.2 > 0.3 {
                    let (w, h) = (u(0.085) * tg.2, u(0.055));
                    let (n1, n2) = (surf(1.08, 0.35, 0.004), surf(1.08, -0.35, 0.004));
                    c.stroke_style(col("#2c3640"));
                    c.line_width(u(0.006).max(1.0));
                    c.begin();
                    c.move_to(n1.0, n1.1);
                    c.line_to(tg.0, tg.1 - h / 2.0);
                    c.line_to(n2.0, n2.1);
                    c.stroke();
                    c.fill_style(col(&pal.tag_bg));
                    c.fill_rect(tg.0 - w / 2.0, tg.1 - h / 2.0, w, h);
                    c.fill_style(col("#22303a"));
                    c.fill_rect(tg.0 - w / 2.0, tg.1 - h / 2.0, w, h * 0.26);
                    c.fill_style(col(&pal.tag_tx));
                    c.text_mid(&m.name, tg.0, tg.1 + h * 0.16, h * 0.42, Some(w * 0.92));
                }
            }
        }),
    ));
    // head, hair, hard hat
    parts.push((
        j.hc.z + 0.09,
        Box::new(|c: &mut C2| {
            let yh = j.yaw_h;
            let (fx, fzh, rx, rz) = (yh.sin(), yh.cos(), -yh.cos(), yh.sin());
            let h = pp(j.hc);
            let (hx, hy) = (h.0, h.1 - j.hp * u(0.012));
            let w = u((0.05 * rx).hypot(0.063 * fx));
            let nk = pp(add(j.p, mul(j.sp, 0.3)));
            let tail = |c: &mut C2| {
                limb(
                    c,
                    (hx - fx * u(0.05), hy + u(0.012)),
                    (hx - fx * u(0.075), hy + u(0.1)),
                    u(0.022),
                    u(0.012),
                    &pal.hair,
                )
            };
            limb(
                c,
                nk,
                (hx - fx * u(0.008), hy + u(0.03)),
                u(0.034),
                u(0.03),
                &pal.skin,
            );
            if bd.pony && fzh >= 0.0 {
                tail(c);
            }
            c.fill_style(col(&pal.hair));
            c.begin();
            c.ellipse(
                hx - fx * u(0.007),
                hy - u(0.004),
                w + u(0.004),
                u(0.071),
                0.0,
            );
            c.fill();
            let fr = if fzh >= 0.0 {
                w * (0.56 + 0.44 * fzh)
            } else {
                w * 0.56 * cl((fzh + 0.62) / 0.62, 0.0, 1.0)
            };
            if fr > 0.5 {
                let sg = if fx == 0.0 { 1.0 } else { fx.signum() };
                let fcx = hx + sg * (w - fr) * if fx.abs() > 0.02 { 1.0 } else { 0.0 };
                c.begin();
                c.ellipse(fcx, hy + u(0.006), fr, u(0.069), 0.0);
                c.fill_style(col(&pal.skin));
                c.fill();
            }
            for s in [1.0, -1.0] {
                if s * rz > 0.2 {
                    c.fill_style(col(&pal.skin));
                    c.begin();
                    c.ellipse(
                        hx + s * rx * u(0.05) - fx * u(0.008),
                        hy + u(0.01),
                        u(0.011),
                        u(0.019),
                        0.0,
                    );
                    c.fill();
                }
            }
            if bd.pony && fzh < 0.0 {
                tail(c);
            }
            let (yb, dx, rw) = (hy - u(0.02), hx - fx * u(0.006), w + u(0.015));
            c.begin();
            c.ellipse_arc(dx, yb, rw, u(0.066), 0.0, PI, TAU);
            c.close();
            c.fill_style(col(&pal.hat));
            c.fill();
            c.begin();
            c.ellipse(
                hx + fx * u(0.03),
                yb,
                rw + u(0.004) + u(0.022) * fx.abs(),
                u(0.0095),
                0.0,
            );
            c.fill();
        }),
    ));
    if let Some(t) = tile {
        parts.push((
            t.c.z,
            Box::new(move |c: &mut C2| {
                draw_tile2(
                    c,
                    x0 + t.c.x * sz,
                    y0 - t.c.y * sz,
                    t.tw * t.s,
                    t.th * t.s,
                    t.yaw,
                    true,
                )
            }),
        ));
    }
    parts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, d) in &parts {
        d(c);
    }
}

/// drawBacklit(): the dark figure drawn off screen, then a thin rim of wall light round it (strongest on top)
#[allow(clippy::too_many_arguments)]
fn backlit(c: &mut C2, j: &J, x0: f64, y0: f64, sz: f64, m: &Mem, lk: &Look, tile: Option<Tl>) {
    let (bw, bh) = ((2.6 * sz).ceil() as u32, (1.75 * sz).ceil() as u32);
    let (bx, by) = ((x0 - 1.3 * sz).floor(), (y0 - 1.6 * sz).floor());
    let Some(mut fb) = Pixmap::new(bw.max(1), bh.max(1)) else {
        return;
    };
    {
        let mut f = C2::new(&mut fb);
        draw_fig(
            &mut f,
            j,
            x0 - bx,
            y0 - by,
            sz,
            m,
            lk,
            &palette(m, lk),
            tile,
        );
    }
    let mut rb = fb.clone();
    let rim = crate::rgb("#bfeef2");
    for px in rb.pixels_mut() {
        let a = px.alpha();
        let f = |v: f32| ((v * a as f32).round()) as u8;
        *px = tiny_skia::PremultipliedColorU8::from_rgba(
            f(rim.red()),
            f(rim.green()),
            f(rim.blue()),
            a,
        )
        .unwrap();
    }
    let e = (sz * 0.006).max(1.0);
    for (ox, oy, al) in [
        (-e, 0.0, 0.3),
        (e, 0.0, 0.3),
        (0.0, -e * 1.5, 0.75),
        (-e * 0.7, -e, 0.35),
        (e * 0.7, -e, 0.35),
    ] {
        c.image_alpha(&rb, bx + ox, by + oy, bw as f64, bh as f64, al, true);
    }
    c.image_alpha(&fb, bx, by, bw as f64, bh as f64, 1.0, true);
}

const PXINK: [u8; 3] = [23, 18, 31];
/// drawPixel(): the figure drawn about 56 pixels tall into a small picture, snapped to whole pixels and fewer colours,
/// given a 1 px ink outline, an ink line where a dark part meets a light one and a light from the top left, then
/// scaled up without smoothing
#[allow(clippy::too_many_arguments)]
fn pixel(
    c: &mut C2,
    j: &J,
    x: f64,
    y: f64,
    sz: f64,
    m: &Mem,
    lk: &Look,
    detail: f64,
    shade: u8,
    tile: Option<Tl>,
) {
    let art = (detail.round()).min(sz.round()).max(10.0);
    let k = sz / art;
    let (bw, bh) = ((art * 2.6).ceil() as usize, (art * 1.8).ceil() as usize);
    let (ox, oy) = ((art * 1.3).round(), (art * 1.62).round());
    let Some(mut pm) = Pixmap::new(bw as u32, bh as u32) else {
        return;
    };
    // Pixel shading: Sculpted and Splat-painted
    if shade > 0 {
        let pal = px_pal(m, lk);
        let c3 = |h: &str| rgb3(h).map(|v| v / 255.0);
        let cols = [
            &pal.skin, &pal.hair, &pal.shirt, &pal.pants, &pal.boot, &pal.glove, &pal.vest,
            &pal.band, &pal.hat,
        ]
        .map(|h| c3(h));
        let tl = tile.map(|t| Tl {
            tw: t.tw / k,
            th: t.th / k,
            ..t
        });
        let o = crate::pxsculpt::sculpt(j, tl, art, k, shade == 2, cols, bw, bh, ox, oy);
        for (px, q) in pm.pixels_mut().iter_mut().zip(&o) {
            let a = q[3] as f32 / 255.0;
            let f = |v: u8| (v as f32 * a).round() as u8;
            *px = tiny_skia::PremultipliedColorU8::from_rgba(f(q[0]), f(q[1]), f(q[2]), q[3])
                .unwrap();
        }
        c.image_alpha(
            &pm,
            (x - ox * k).round(),
            (y - oy * k).round(),
            (bw as f64 * k).round(),
            (bh as f64 * k).round(),
            1.0,
            false,
        );
        return;
    }
    {
        let mut f = C2::new(&mut pm);
        let tl = tile.map(|t| Tl {
            tw: t.tw / k,
            th: t.th / k,
            ..t
        });
        draw_fig(&mut f, j, ox, oy, art, m, lk, &px_pal(m, lk), tl);
    }
    // the picture's colours, not premultiplied (as getImageData gives them)
    let n = bw * bh;
    let mut d: Vec<[f64; 4]> = pm
        .pixels()
        .iter()
        .map(|p| {
            let a = p.alpha() as f64;
            let un = |v: u8| {
                if a > 0.0 {
                    (v as f64 * 255.0 / a).round().min(255.0)
                } else {
                    0.0
                }
            };
            [un(p.red()), un(p.green()), un(p.blue()), a]
        })
        .collect();
    let mut on = vec![false; n];
    for i in 0..n {
        if d[i][3] >= 120.0 {
            on[i] = true;
            for q in 0..3 {
                d[i][q] = (d[i][q] / 17.0).round() * 17.0;
            }
        }
    }
    let lum = |i: usize| d[i][0] * 0.3 + d[i][1] * 0.59 + d[i][2] * 0.11;
    let mut o = vec![[0u8; 4]; n];
    let cu = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    for yy in 0..bh {
        for x2 in 0..bw {
            let i = yy * bw + x2;
            if !on[i] {
                if (x2 > 0 && on[i - 1])
                    || (x2 < bw - 1 && on[i + 1])
                    || (yy > 0 && on[i - bw])
                    || (yy < bh - 1 && on[i + bw])
                {
                    o[i] = [PXINK[0], PXINK[1], PXINK[2], 255];
                }
                continue;
            }
            let me = lum(i);
            if (x2 > 0 && on[i - 1] && lum(i - 1) - me > 70.0)
                || (yy > 0 && on[i - bw] && lum(i - bw) - me > 70.0)
            {
                o[i] = [
                    cu(d[i][0] * 0.45),
                    cu(d[i][1] * 0.45),
                    cu(d[i][2] * 0.5),
                    255,
                ];
                continue;
            }
            let f = if (yy > 0 && !on[i - bw]) || (x2 > 0 && !on[i - 1]) {
                1.28
            } else if (yy < bh - 1 && !on[i + bw]) || (x2 < bw - 1 && !on[i + 1]) {
                0.68
            } else {
                1.0
            };
            o[i] = [cu(d[i][0] * f), cu(d[i][1] * f), cu(d[i][2] * f), 255];
        }
    }
    for (px, q) in pm.pixels_mut().iter_mut().zip(&o) {
        *px = tiny_skia::PremultipliedColorU8::from_rgba(q[0], q[1], q[2], q[3]).unwrap();
    }
    c.fill_style(col("rgba(0,0,0,.45)"));
    c.fill_rect(
        (x - sz * 0.16).round(),
        (y - k).round(),
        (sz * 0.32).round(),
        (2.0 * k).round().max(2.0),
    );
    c.image_alpha(
        &pm,
        (x - ox * k).round(),
        (y - oy * k).round(),
        (bw as f64 * k).round(),
        (bh as f64 * k).round(),
        1.0,
        false,
    );
}

/// Pixel detail and Pixel shading (0 Flat, 1 Sculpted, 2 Splat-painted)
pub(crate) fn px_of(s: &serde_json::Map<String, serde_json::Value>) -> (f64, u8) {
    let d = s.get("pxDetail").and_then(|v| v.as_f64()).unwrap_or(56.0);
    let sh = match s.get("pxShade").and_then(|v| v.as_str()) {
        Some("Sculpted") => 1,
        Some("Splat-painted") => 2,
        _ => 0,
    };
    (if d == 0.0 { 56.0 } else { d }, sh)
}

/// is this Character style drawn here (not Classic)
pub fn style_on(st: &str) -> bool {
    st == "Backlit" || st == "Pixel" || st == "Hand-drawn"
}

/// the height of crew member ix in this style (the Hand-drawn figures have their own; Backlit and Pixel bodies differ)
pub(crate) fn height_of(st: &str, ix: i64) -> f64 {
    if st == "Hand-drawn" {
        crate::hd::height(ix)
    } else {
        bd_of(ix).h
    }
}

/// drawActor(): one technician (crew member ix) in the Hand-drawn, Backlit or Pixel style, feet at (x, yy), sz tall,
/// with the motion-captured walk blended in by `walk` (Hand-drawn only); returns the skeleton
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_actor(
    c: &mut C2,
    st: &str,
    px: (f64, u8),
    o: &Po,
    ix: i64,
    walk: crate::hd::Walk,
    x: f64,
    yy: f64,
    sz: f64,
    m: &Mem,
    lk: &Look,
    tile: Option<Tl>,
) -> J {
    if st == "Hand-drawn" {
        if let Some(k) = crate::hd::k_of(ix) {
            let o2 = Po { k: Some(k), bd: Bd { h: 1.0, w: 1.0, hip: 1.0, pony: false }, ..*o };
            let j = solve(&o2);
            if crate::hd::draw(c, ix, &j, x, yy, sz, m, lk, tile, walk) {
                return j;
            }
        }
    }
    let j = solve(o);
    if st == "Pixel" {
        pixel(c, &j, x, yy, sz, m, lk, px.0, px.1, tile);
    } else {
        backlit(c, &j, x, yy, sz, m, lk, tile);
    }
    j
}

/// pose() and draw(): wall w's technician at this moment of the build (walking in, carrying, placing, locking,
/// walking out) in the Backlit or Pixel style, clipped to the wall. `ox, oy` move the drawing.
#[allow(clippy::too_many_arguments)]
pub fn draw_build(
    pm: &mut Pixmap,
    ox: f64,
    oy: f64,
    w: &Wall,
    ws: &WS,
    lk: &Look,
    crew: &[Mem],
    st: &str,
    px: (f64, u8),
    sz_box: f64,
) {
    let (rx, ry, tw, th) = w.slot;
    let (l0, r0, t0, b0) = (0.0, w.ww, 0.0, w.wh);
    let ix: i64 = if !crew.is_empty() && ws.m >= 0 {
        ws.m as i64 % crew.len() as i64
    } else {
        0
    };
    let def = Mem {
        name: String::new(),
        skin: "#e0ac69".into(),
        face: None,
        hair: "#2b1d14".into(),
    };
    let m = if crew.is_empty() {
        &def
    } else {
        &crew[ix as usize]
    };
    let bd = bd_of(ix);
    let base = 6f64.max(sz_box.min((b0 - t0) / 1.12));
    let sz = base * height_of(st, ix);
    let cs = 1f64.min(base / (w.th * 2.4)).min(0.45 * base / w.tw);
    let sx = l0 + rx + tw / 2.0;
    let cy = t0 + ry + th / 2.0;
    let ef = if w.corner.to_ascii_lowercase().contains("right") {
        -1.0
    } else {
        1.0
    };
    let (lo, hi) = (l0 + 0.3 * sz, r0 - 0.3 * sz);
    let xs = if lo > hi {
        (l0 + r0) / 2.0
    } else {
        cl(sx - ef * 0.07 * sz, lo, hi)
    };
    let off = if ef > 0.0 {
        l0 - 0.55 * sz
    } else {
        r0 + 0.55 * sz
    };
    let ground = b0 - 0.03 * base;
    let yy = ground.min((t0 + 1.1 * base).max(ground.min(t0 + ry + th + 0.8 * base)));
    let p = (ws.pt / D[ws.ph as usize]).min(1.0);
    let wy = ef * 1.36;
    let dx = (sx - xs) / sz;
    let ty0 = (yy - cy) / sz;
    let psi_w = dx.atan2(ZW);
    let (hw, hh) = (tw / 2.0 / sz, th / 2.0 / sz);
    let dist = (xs - off).abs() / sz;
    let mut x = xs;
    let mut o = Po {
        psi: wy,
        bd,
        ..Default::default()
    };
    let mut tile: Option<(V3, f64, f64, bool)> = None;
    let mut walk: crate::hd::Walk = None;
    match ws.ph {
        Ph::Walkin | Ph::Move => {
            let tau = ((if ws.ph == Ph::Walkin { 0.0 } else { D[0] }) + ws.pt) / (D[0] + D[1]);
            let e = 1.0 - (1.0 - tau.min(1.0)).powf(1.7);
            x = off + (xs - off) * e;
            let n = cl((dist / 0.31).round(), 2.0, 12.0);
            let ls = dist / n;
            let rem = (xs - x).abs() / sz;
            o.step = ls;
            o.phi = 0.6 * PI - PI * rem / ls;
            o.lift = (rem / (0.5 * ls)).min(1.0);
            o.lean = -0.05;
            o.head_yaw = -ef * 0.3;
            walk = Some(((rem / 0.22).min(1.0), dist - rem));
            let tc = add(
                carry_at(wy),
                v3(0.0, -0.012 * (2.0 * o.phi).cos() * o.lift, 0.0),
            );
            tile = Some((tc, wy, cs, false));
            o.hands = Some(rp_hands(tc, wy, cs, 0.0, hw, hh, 1.0, 1.0));
        }
        Ph::Place => {
            let psi = ang_l(wy, psi_w, ss(p / 0.45));
            let kq = ss((p - 0.3) / 0.7);
            let c0 = carry_at(psi);
            let slot = v3(dx, ty0, ZW);
            let mut tc = lerp3(c0, slot, kq);
            tc.y += (PI * kq).sin() * 0.03;
            let sc = cs + (1.0 - cs) * kq;
            let yaw = ang_l(psi, PI, kq);
            let cr = cr_f(tc.y) * (kq * 1.6).min(1.0);
            o.psi = psi;
            o.crouch = cr;
            o.lean = -0.05 * (1.0 - kq) + kq * (0.1 + 1.15 * cr);
            o.spread = 0.035 * kq;
            o.head_pitch = cl((tc.y - 0.93 + cr) * 0.9, -0.5, 0.4) * kq;
            tile = Some((tc, yaw, sc, false));
            o.hands = Some(rp_hands(tc, yaw, sc, cr, hw, hh, 1.0, 1.0));
        }
        Ph::Lock => {
            let slot = v3(dx, ty0, ZW);
            let cr0 = cr_f(ty0);
            let rel = ss((p - 0.72) / 0.28);
            let cr = cr0 * (1.0 - 0.45 * rel);
            let li = if ef > 0.0 { 0 } else { 1 };
            o.psi = psi_w;
            o.crouch = cr;
            o.lean = 0.1 + 1.15 * cr + 0.035 * (PI * cl((p - 0.25) / 0.4, 0.0, 1.0)).sin();
            o.spread = 0.035;
            o.head_pitch = cl((ty0 - 0.93 + cr) * 0.9, -0.5, 0.4) * (1.0 - rel);
            tile = Some((slot, PI, 1.0, true));
            let mut hs = rp_hands(slot, PI, 1.0, cr, hw, hh, 1.0 - rel, 1.0 - rel);
            // one hand leaves the edge, goes to the lock on the top edge and turns it
            let g = ss(p / 0.3);
            let tw2 = ss((p - 0.3) / 0.3);
            let h = hs[li].0;
            let lk_ = v3(
                h.x,
                (ty0 + hh - 0.045).min(0.8 - cr + 0.1) - tw2 * 0.04,
                h.z,
            );
            let mut nh = lerp3(h, lk_, g);
            nh.z += (tw2 * PI).sin() * 0.02;
            hs[li].0 = nh;
            o.hands = Some(hs);
        }
        Ph::Walkout => {
            let cr0 = cr_f(ty0) * 0.55;
            let up = ss(p / 0.25);
            let xw = -ef * 1.36;
            let q = ((p - 0.2) / 0.8).max(0.0);
            x = xs + (off - xs) * q.powf(1.7);
            let n = cl((dist / 0.33).round(), 2.0, 12.0);
            let ls = dist / n;
            let tr = (x - xs).abs() / sz;
            o.psi = ang_l(psi_w, xw, ss((p - 0.04) / 0.4));
            o.crouch = cr0 * (1.0 - up);
            o.lean = (0.1 + 1.15 * cr0) * (1.0 - up) * 0.6;
            o.spread = 0.035 * (1.0 - up);
            o.step = ls * (p / 0.25).min(1.0);
            o.phi = 0.6 * PI + PI * tr / ls;
            o.lift = (tr / (0.3 * ls)).min(1.0);
            o.amp = (p / 0.35).min(1.0);
            o.head_yaw = ef * 0.3 * ss((p - 0.3) / 0.3);
            walk = Some((ss((p - 0.22) / 0.22), tr));
        }
        _ => return,
    }
    let mut c = C2::new(pm);
    c.translate(ox, oy);
    c.begin();
    c.rect(l0, t0, r0 - l0, b0 - t0);
    c.clip();
    // once the tile sits in its slot it belongs to the wall and is drawn under the technician
    let mut tl = tile.map(|(cc, yaw, s, _)| Tl {
        c: cc,
        yaw,
        s,
        tw,
        th,
    });
    if let Some((cc, _, _, true)) = tile {
        draw_tile2(
            &mut c,
            x + cc.x * sz,
            yy - cc.y * sz,
            tw,
            th,
            PI,
            st == "Backlit",
        );
        tl = None;
    }
    draw_actor(&mut c, st, px, &o, ix, walk, x, yy, sz, m, lk, tl);
}
