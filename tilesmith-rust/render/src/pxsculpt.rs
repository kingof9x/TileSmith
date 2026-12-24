//! Pixel shading (Technicians › Pixel shading): Sculpted and Splat-painted build the Pixel figure from 3D shapes on
//! the same skeleton, light it from the top left with a rim light from behind, snap each part to a small hand-made
//! palette ramp (shadows cooler, lights warmer) with 50% checker dithering, and ink the outline and the edges where one
//! part sits in front of another. Splat-painted adds small splats that each pick their own shade and stick to the
//! body. Ported from pxShapes(), pxSculpt() and its shader in index.html (there ray-marched with WebGL2; here on the
//! processor, each pixel only testing the shapes near it). The idea follows pixel-splats (Apache-2.0 licence,
//! github.com/patch-gg/pixel-splats).
use crate::cx::{lerp, lerp3, Tl, J, V3};

/// one shape: a tapered capsule (a to b, radii r1 and r2), or an ellipsoid / box at a with axes ax and radii r
#[derive(Clone, Copy)]
struct Pr {
    /// 0 capsule, 1 ellipsoid, 2 box
    k: u8,
    a: [f64; 3],
    b: [f64; 3],
    r1: f64,
    r2: f64,
    ax: [[f64; 3]; 3],
    r: [f64; 3],
    /// colour slot: 0 skin 1 hair 2 shirt 3 pants 4 boot 5 glove 6 vest 7 band 8 hat 9 tile 13 eyes; 14 head and
    /// 15 torso pick per point
    ci: u8,
    tor: bool,
    cut: bool,
    /// the shape's bounds on screen (x0, x1, y0, y1, in figure units), widened so a pixel outside never needs it
    bx: [f64; 4],
}

fn d3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn s3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn l3(a: [f64; 3]) -> f64 {
    d3(a, a).sqrt()
}
fn nr(a: [f64; 3]) -> [f64; 3] {
    let l = l3(a);
    let l = if l != 0.0 { l } else { 1.0 };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn cr(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn av(v: V3) -> [f64; 3] {
    [v.x, v.y, v.z]
}

/// pxShapes(): the figure as shapes: tapered capsules for limbs, three ellipsoids for the torso, the head, hat dome
/// and brim, the tile
fn shapes(j: &J, tile: Option<Tl>, tsc: f64) -> Vec<Pr> {
    let bd = j.bd;
    let mut p: Vec<Pr> = vec![];
    let z3 = [0.0; 3];
    let cap = |p: &mut Vec<Pr>, a: V3, b: V3, r1: f64, r2: f64, ci: u8| {
        p.push(Pr {
            k: 0,
            a: av(a),
            b: av(b),
            r1,
            r2,
            ax: [z3; 3],
            r: z3,
            ci,
            tor: false,
            cut: false,
            bx: [0.0; 4],
        })
    };
    #[allow(clippy::too_many_arguments)]
    let el = |p: &mut Vec<Pr>,
              c: [f64; 3],
              ax: [[f64; 3]; 3],
              r: [f64; 3],
              ci: u8,
              k: u8,
              cut: bool,
              tor: bool| {
        p.push(Pr {
            k,
            a: c,
            b: z3,
            r1: 0.0,
            r2: 0.0,
            ax,
            r,
            ci,
            tor,
            cut,
            bx: [0.0; 4],
        })
    };
    for i in 0..2 {
        let (h, k, an, he, to) = (j.hip[i], j.kn[i], j.an[i], j.heel[i], j.toe[i]);
        cap(&mut p, h, k, 0.07 * bd.hip, 0.052, 3);
        cap(&mut p, k, an, 0.05, 0.038, 3);
        let ft = V3 {
            x: (an.x * 1.2 + he.x * 0.8) / 2.0,
            y: (an.y + he.y) / 2.0 + 0.004,
            z: (an.z * 1.2 + he.z * 0.8) / 2.0,
        };
        cap(&mut p, an, ft, 0.034, 0.032, 4);
        let a = V3 {
            x: he.x,
            y: he.y + 0.016,
            z: he.z,
        };
        let b = V3 {
            x: lerp(he.x, to.x, 0.86),
            y: lerp(he.y, to.y, 0.86) + 0.02,
            z: lerp(he.z, to.z, 0.86),
        };
        cap(&mut p, a, b, 0.03, 0.024, 4);
    }
    for i in 0..2 {
        let (sh, e) = (j.sh[i], j.el[i]);
        let sl = lerp3(sh, e, 0.6);
        cap(&mut p, sh, sl, 0.05, 0.046, 2);
        cap(&mut p, sl, e, 0.043, 0.038, 0);
        cap(&mut p, e, j.wr[i], 0.037, 0.029, 0);
        cap(&mut p, j.wr[i], j.hd[i], 0.031, 0.025, 5);
    }
    let sp = nr(av(j.sp));
    let pp = av(j.p);
    let tor = |p: &mut Vec<Pr>, t: f64, yaw: f64, a: f64, b: f64, h: f64| {
        let lat = nr(cr(sp, [yaw.sin(), 0.0, yaw.cos()]));
        let fw = nr(cr(lat, sp));
        let c = [
            pp[0] + sp[0] * t * 0.285,
            pp[1] + sp[1] * t * 0.285,
            pp[2] + sp[2] * t * 0.285,
        ];
        el(p, c, [lat, sp, fw], [a, h, b], 15, 1, false, true);
    };
    tor(&mut p, 0.03, j.yaw_p, 0.086 * bd.hip, 0.072, 0.085);
    tor(
        &mut p,
        0.45,
        lerp(j.yaw_p, j.yaw_c, 0.45),
        0.094 * bd.w,
        0.074,
        0.12,
    );
    tor(&mut p, 0.86, j.yaw_c, 0.112 * bd.w, 0.077, 0.13);
    let yh = j.yaw_h;
    let fw = [yh.sin(), 0.0, yh.cos()];
    let lat = [-yh.cos(), 0.0, yh.sin()];
    let hc = av(j.hc);
    let nk = [
        pp[0] + sp[0] * 0.3,
        pp[1] + sp[1] * 0.3,
        pp[2] + sp[2] * 0.3,
    ];
    let ax = [lat, [0.0, 1.0, 0.0], fw];
    let v = |a: [f64; 3]| V3 {
        x: a[0],
        y: a[1],
        z: a[2],
    };
    cap(
        &mut p,
        v(nk),
        v([hc[0] - fw[0] * 0.008, hc[1] - 0.03, hc[2] - fw[2] * 0.008]),
        0.034,
        0.03,
        0,
    );
    el(&mut p, hc, ax, [0.05, 0.071, 0.063], 14, 1, false, false);
    if bd.pony {
        cap(
            &mut p,
            v([hc[0] - fw[0] * 0.05, hc[1] - 0.012, hc[2] - fw[2] * 0.05]),
            v([hc[0] - fw[0] * 0.075, hc[1] - 0.1, hc[2] - fw[2] * 0.075]),
            0.022,
            0.012,
            1,
        );
    }
    let hb = [hc[0] - fw[0] * 0.006, hc[1] + 0.02, hc[2] - fw[2] * 0.006];
    el(&mut p, hb, ax, [0.068, 0.07, 0.075], 8, 1, true, false);
    el(
        &mut p,
        [hb[0] + fw[0] * 0.03, hb[1] - 0.002, hb[2] + fw[2] * 0.03],
        ax,
        [0.078, 0.011, 0.1],
        8,
        1,
        false,
        false,
    );
    if let Some(t) = tile {
        let (s, y) = (t.s, t.yaw);
        el(
            &mut p,
            av(t.c),
            [
                [-y.cos(), 0.0, y.sin()],
                [0.0, 1.0, 0.0],
                [-y.sin(), 0.0, -y.cos()],
            ],
            [
                t.tw * s / tsc / 2.0,
                t.th * s / tsc / 2.0,
                0.13 * t.tw.min(t.th) * s / tsc / 2.0,
            ],
            9,
            2,
            false,
            false,
        );
    }
    p.truncate(30);
    p
}

/// a tapered capsule (round cone) from a to b, radii r1 and r2
fn rc(p: [f64; 3], a: [f64; 3], b: [f64; 3], r1: f64, r2: f64) -> f64 {
    let ba = s3(b, a);
    let l2 = d3(ba, ba);
    if l2 < 1e-8 {
        return l3(s3(p, a)) - r1;
    }
    let rr = r1 - r2;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = s3(p, a);
    let y = d3(pa, ba);
    let z = y - l2;
    let q = [
        pa[0] * l2 - ba[0] * y,
        pa[1] * l2 - ba[1] * y,
        pa[2] * l2 - ba[2] * y,
    ];
    let x2 = d3(q, q);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = rr.signum() * rr * rr * x2;
    let sg = |v: f64| {
        if v > 0.0 {
            1.0
        } else if v < 0.0 {
            -1.0
        } else {
            0.0
        }
    };
    if sg(z) * a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - r2;
    }
    if sg(y) * a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - r1;
    }
    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - r1
}
fn el(q: [f64; 3], r: [f64; 3]) -> f64 {
    let k0 = l3([q[0] / r[0], q[1] / r[1], q[2] / r[2]]);
    let k1 = l3([
        q[0] / (r[0] * r[0]),
        q[1] / (r[1] * r[1]),
        q[2] / (r[2] * r[2]),
    ]);
    if k1 > 0.0 {
        k0 * (k0 - 1.0) / k1
    } else {
        -r[0].min(r[1].min(r[2]))
    }
}
fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}
fn prim(s: &Pr, p: [f64; 3]) -> f64 {
    if s.k == 0 {
        return rc(p, s.a, s.b, s.r1, s.r2);
    }
    let d = s3(p, s.a);
    let l = [d3(d, s.ax[0]), d3(d, s.ax[1]), d3(d, s.ax[2])];
    if s.k == 2 {
        let e = [
            l[0].abs() - s.r[0],
            l[1].abs() - s.r[1],
            l[2].abs() - s.r[2],
        ];
        return l3([e[0].max(0.0), e[1].max(0.0), e[2].max(0.0)])
            + e[0].max(e[1].max(e[2])).min(0.0)
            - 0.004;
    }
    let mut v = el(l, s.r);
    if s.cut {
        v = v.max(-(l[1] - 0.004));
    }
    v
}
/// the nearest shape: (distance, shape index)
fn scn(ps: &[Pr], ix: &[usize], p: [f64; 3]) -> (f64, usize) {
    let (mut best, mut bi, mut tor) = (1e9, usize::MAX, 1e9);
    for &i in ix {
        let s = &ps[i];
        let mut d = prim(s, p);
        if s.tor {
            tor = smin(tor, d, 0.05);
            d = tor;
        }
        if d < best {
            best = d;
            bi = i;
        }
    }
    (best, bi)
}
/// the shader's hash (its exact pattern differs from one graphics card to another anyway)
fn hs(v: [f64; 3]) -> f64 {
    let x = d3(v, [127.1, 311.7, 74.7]).sin() * 43758.5453;
    x - x.floor()
}
fn ramp(c: [f64; 3], k: i32) -> [f64; 3] {
    let sh = [34.0 / 255.0, 26.0 / 255.0, 62.0 / 255.0];
    let wm = [1.0, 246.0 / 255.0, 214.0 / 255.0];
    let mx = |a: [f64; 3], b: [f64; 3], t: f64| {
        [
            lerp(a[0], b[0], t),
            lerp(a[1], b[1], t),
            lerp(a[2], b[2], t),
        ]
    };
    match k {
        i32::MIN..=0 => mx(c.map(|v| v * 0.36), sh, 0.38),
        1 => mx(c.map(|v| v * 0.62), sh, 0.18),
        2 => c,
        3 => mx(c.map(|v| (v * 1.1).min(1.0)), wm, 0.2),
        _ => mx(c, wm, 0.5),
    }
}

const PXINK: [u8; 3] = [23, 18, 31];

/// pxSculpt(): the shaded figure as RGBA (not premultiplied), bw x bh, feet at (ox, oy), art pixels tall; the
/// colours are the slots of the Pixel palette (skin, hair, shirt, pants, boot, glove, vest, band, hat)
#[allow(clippy::too_many_arguments)]
pub(crate) fn sculpt(
    j: &J,
    tile: Option<Tl>,
    art: f64,
    k: f64,
    splat: bool,
    cols: [[f64; 3]; 9],
    bw: usize,
    bh: usize,
    ox: f64,
    oy: f64,
) -> Vec<[u8; 4]> {
    let mut ps = shapes(j, tile, art * k);
    // C: the colour of each slot
    let mut cc = [[0.0; 3]; 16];
    cc[..9].copy_from_slice(&cols);
    cc[9] = [
        0x3b as f64 / 255.0,
        0x42 as f64 / 255.0,
        0x4b as f64 / 255.0,
    ];
    cc[13] = [
        0x15 as f64 / 255.0,
        0x10 as f64 / 255.0,
        0x18 as f64 / 255.0,
    ];
    // the figure's box, and each shape's own (widened by what the smooth join, normals and shading look at)
    let (mut x0, mut x1, mut y0, mut y1) = (1e9f64, -1e9f64, 1e9f64, -1e9f64);
    for s in ps.iter_mut() {
        let r = (if s.k == 0 {
            s.r1.max(s.r2)
        } else {
            s.r[0].max(s.r[1]).max(s.r[2]) * if s.k == 2 { 1.8 } else { 1.05 }
        }) + 0.03;
        let pts: Vec<[f64; 3]> = if s.k == 0 { vec![s.a, s.b] } else { vec![s.a] };
        let mut b = [1e9f64, -1e9f64, 1e9f64, -1e9f64];
        for q in &pts {
            x0 = x0.min(q[0] - r);
            x1 = x1.max(q[0] + r);
            y0 = y0.min(q[1] - r);
            y1 = y1.max(q[1] + r);
            let m = r + 0.2;
            b = [
                b[0].min(q[0] - m),
                b[1].max(q[0] + m),
                b[2].min(q[1] - m),
                b[3].max(q[1] + m),
            ];
        }
        // the box and tile are not round: use their full extent
        if s.k == 2 {
            let e = s.r[0].abs() + s.r[1].abs() + s.r[2].abs() + 0.2;
            b = [s.a[0] - e, s.a[0] + e, s.a[1] - e, s.a[1] + e];
        }
        s.bx = b;
    }
    let bh_f = bh as f64;
    let (bx0, by0, bx1, by1) = (
        ox + x0 * art - 2.0,
        (bh_f - oy) + y0 * art - 2.0,
        ox + x1 * art + 2.0,
        (bh_f - oy) + y1 * art + 2.0,
    );
    let jp = av(j.p);
    let js = nr(av(j.sp));
    let (ix_max_x, _) = (bw, bh);
    let mut rgba = vec![[0u8; 4]; bw * bh];
    let mut dep = vec![-9.0f64; bw * bh];
    let lk = nr([-0.55, 0.62, 0.56]);
    let lr = nr([0.75, 0.25, -0.6]);
    let mut near: Vec<usize> = Vec::with_capacity(32);
    for yy in 0..bh {
        let fy = (bh - 1 - yy) as f64 + 0.5;
        if fy < by0 || fy > by1 {
            continue;
        }
        for xx in 0..ix_max_x {
            let fx = xx as f64 + 0.5;
            if fx < bx0 || fx > bx1 {
                continue;
            }
            let (wx, wy) = ((fx - ox) / art, (fy - (bh_f - oy)) / art);
            near.clear();
            for (i, s) in ps.iter().enumerate() {
                if wx >= s.bx[0] && wx <= s.bx[1] && wy >= s.bx[2] && wy <= s.bx[3] {
                    near.push(i);
                }
            }
            if near.is_empty() {
                continue;
            }
            let mut z = 1.2;
            let mut hit = None;
            for _ in 0..72 {
                let r = scn(&ps, &near, [wx, wy, z]);
                if r.0 < 0.0015 {
                    hit = Some(r.1);
                    break;
                }
                z -= (r.0 * 0.8).max(0.002);
                if z < -1.2 {
                    break;
                }
            }
            let Some(bi) = hit else { continue };
            let p = [wx, wy, z];
            let e = 0.004;
            let f =
                |dx: f64, dy: f64, dz: f64| scn(&ps, &near, [p[0] + dx, p[1] + dy, p[2] + dz]).0;
            let (k1, k2, k3, k4) = (f(e, -e, -e), f(-e, -e, e), f(-e, e, -e), f(e, e, e));
            let n = nr([k1 - k2 - k3 + k4, -k1 - k2 + k3 + k4, -k1 + k2 - k3 + k4]);
            let mut ao = 1.0;
            for jj in 1..=3 {
                let hh = 0.025 * jj as f64;
                ao -= (hh - f(n[0] * hh, n[1] * hh, n[2] * hh)) * (2.2 / jj as f64);
            }
            let ao = ao.clamp(0.35, 1.0);
            let v = (0.18 + 0.85 * d3(n, lk).max(0.0) + 0.22 * (0.5 + 0.5 * n[1])) * ao
                + 0.55 * d3(n, lr).max(0.0).powi(2);
            let mut idx = (v * 2.6).clamp(0.0, 4.0);
            let s = &ps[bi];
            if splat {
                let q = if s.k == 0 {
                    let ba = s3(s.b, s.a);
                    let t = d3(s3(p, s.a), ba) / d3(ba, ba).max(1e-6);
                    let bn = nr(ba);
                    let u = nr(cr(
                        bn,
                        if bn[2].abs() < 0.9 {
                            [0.0, 0.0, 1.0]
                        } else {
                            [1.0, 0.0, 0.0]
                        },
                    ));
                    let w = cr(bn, u);
                    let qq = s3(
                        p,
                        [s.a[0] + ba[0] * t, s.a[1] + ba[1] * t, s.a[2] + ba[2] * t],
                    );
                    [t * l3(ba), d3(qq, w).atan2(d3(qq, u)) * s.r1, 0.0]
                } else {
                    let d = s3(p, s.a);
                    [d3(d, s.ax[0]), d3(d, s.ax[1]), d3(d, s.ax[2])]
                };
                let g = q.map(|v| (v / 0.022 + 0.5).floor());
                let fyc = s.ci as f64;
                idx = (idx
                    + (hs(g.map(|v| v + fyc * 13.0 + 3.0)) - 0.5) * 1.1
                    + (hs(g.map(|v| (v / 3.0).floor() + fyc)) - 0.5) * 0.6)
                    .clamp(0.0, 4.0);
            }
            // material: a fixed colour, or the head (face, hair, eyes) or the torso (trousers, vest with two bands, collar)
            let mut ci = s.ci as usize;
            if ci == 14 {
                let d = s3(p, s.a);
                let (fw, sd, up) = (d3(d, s.ax[2]), d3(d, s.ax[0]), d3(d, s.ax[1]));
                ci = if fw < -0.012 || up > 0.035 {
                    1
                } else if fw > 0.04
                    && (sd.abs() - 0.021).abs() < 0.009
                    && (up - 0.004).abs() < 0.011
                {
                    13
                } else {
                    0
                };
            } else if ci == 15 {
                let t = d3(s3(p, jp), js) / 0.285;
                ci = if t < 0.24 {
                    3
                } else if t > 1.04 {
                    2
                } else if (t > 0.33 && t < 0.4) || (t > 0.47 && t < 0.54) {
                    7
                } else {
                    6
                };
            }
            let fl = idx.floor();
            let fr = idx - fl;
            let pk = if fr < 0.38 {
                fl
            } else if fr > 0.62 {
                fl + 1.0
            } else if (fx + fy - 1.0).rem_euclid(2.0) < 0.5 {
                fl + 1.0
            } else {
                fl
            } as i32;
            let c = ramp(cc[ci], pk.min(4));
            let u8c = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let depth = (z + 1.25) / 2.5 * 0.996 + 0.004;
            let db = u8c(depth);
            if db == 0 {
                continue;
            }
            rgba[yy * bw + xx] = [u8c(c[0]), u8c(c[1]), u8c(c[2]), 255];
            dep[yy * bw + xx] = db as f64 / 255.0;
        }
    }
    // ink: round the outside, and darken the far side of a depth step inside
    let mut o2 = rgba.clone();
    for yy in 1..bh.saturating_sub(1) {
        for xx in 1..bw.saturating_sub(1) {
            let i = yy * bw + xx;
            if dep[i] < 0.0 {
                if dep[i - 1] >= 0.0
                    || dep[i + 1] >= 0.0
                    || dep[i - bw] >= 0.0
                    || dep[i + bw] >= 0.0
                {
                    o2[i] = [PXINK[0], PXINK[1], PXINK[2], 255];
                }
                continue;
            }
            if dep[i - 1].max(dep[i + 1]).max(dep[i - bw]).max(dep[i + bw]) - dep[i] > 0.018 {
                let q = rgba[i];
                let f = |v: u8, a: f64, ink: u8| {
                    (v as f64 * a + ink as f64 * 0.3).round().clamp(0.0, 255.0) as u8
                };
                o2[i] = [
                    f(q[0], 0.42, PXINK[0]),
                    f(q[1], 0.42, PXINK[1]),
                    f(q[2], 0.45, PXINK[2]),
                    255,
                ];
            }
        }
    }
    // a contact shadow on the floor: solid in the middle, a 50% checker at the edge
    let cx = ox + j.p.x * art;
    let hw = 0.2 * art;
    let sh = (art / 28.0).max(2.0);
    let mut yy = (oy - sh / 2.0).floor();
    while yy <= oy + sh {
        let mut xx = (cx - hw).floor();
        while xx <= cx + hw {
            if xx >= 0.0 && (xx as usize) < bw && yy >= 0.0 && (yy as usize) < bh {
                let q = yy as usize * bw + xx as usize;
                let e = ((xx - cx) / hw).powi(2) + ((yy - oy - sh / 4.0) / sh).powi(2);
                if o2[q][3] == 0 && !(e > 1.0 || (e > 0.45 && (xx as i64 + yy as i64) & 1 == 1)) {
                    o2[q] = [8, 8, 14, 170];
                }
            }
            xx += 1.0;
        }
        yy += 1.0;
    }
    o2
}
