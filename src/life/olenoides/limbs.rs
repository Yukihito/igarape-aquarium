use super::{Mesh, Skin, V, bell, ease, part, tube};
use crate::scene::Material as Mat;
use std::f32::consts::PI;

// Four post-antennal head pairs, seven thoracic pairs, five under the
// pygidium. The front pairs face forward and the last ones fan backwards.
pub(super) const PAIRS: usize = 16;
pub(super) fn plate(pair: usize) -> usize {
    pair.saturating_sub(3).min(super::TAIL)
}
pub(super) struct Limb {
    pub root: V,
    pub foot: V,
    pub side: f32,
    pub size: f32,
}
pub(super) fn limb(slot: usize) -> Limb {
    let i = slot / 2;
    let s = if slot.is_multiple_of(2) { -1. } else { 1. };
    let x = [
        28.2, 24.1, 20.3, 16.3, 12.1, 8.1, 4.1, 0.1, -3.9, -7.9, -11.9, -15.6, -19.2, -22.5, -25.6,
        -28.6,
    ][i];
    let size = [
        0.57, 0.76, 0.89, 0.98, 1., 1.03, 1.04, 1.04, 1.02, 0.99, 0.94, 0.88, 0.79, 0.68, 0.55,
        0.39,
    ][i];
    let sweep = [
        8.3, 5.9, 3.1, 1., -0.8, -2.1, -3.8, -5.6, -7.4, -9.3, -10.8, -12., -12.6, -12.9, -12.8,
        -12.3,
    ][i];
    Limb {
        root: V(x, 6.95, s * (3.35 + size)),
        foot: V(x + sweep, 0., s * (4.1 + 20.65 * size)),
        side: s,
        size,
    }
}

fn pod(m: &mut Mesh, skin: Skin, p: V, r: V, detail: usize) {
    m.ellipsoid(p * 0.001, r * 0.001, skin, detail);
}

fn leg(m: &mut Mesh, shell: Skin, slot: usize, fine: bool) {
    let Limb {
        root,
        foot,
        side: s,
        size: k,
    } = limb(slot);
    let id = shell.animal as usize;
    let coxa = part(id, Mat::Trilobite, V(0.337, 0.248, 0.172));
    let skin = part(id, Mat::TrilobiteLimb, V(0.405, 0.329, 0.233));
    let d = if fine { 2 } else { 1 };
    // The inner edge of the wedge carries a comb facing the food groove.
    pod(
        m,
        coxa,
        root + V(0., -0.86, -s * 0.69),
        V(1.83, 2.50, 2.46) * k.sqrt(),
        8 * d,
    );
    for j in 0..4 {
        let p = root + V((j as f32 - 1.5) * 0.61, -1.98, -s * 2.03) * k.sqrt();
        let tip = p + V(0.35, -0.73, -s * (1.27 + 0.32 * (j % 2) as f32)) * k;
        tube(m, coxa, 2, 3 + d, -1., |t| {
            (p.lerp(tip, t), 0.32 * (1. - t) * k, 1. - 0.52 * t, 0.)
        });
    }
    // Locally stiff articles with dark, narrow arthrodial cuffs. The
    // returning foot flexes chiefly at the two proximal bends.
    let bend = |f: f32| {
        let p = root.lerp(foot, f);
        V(
            p.0 + 0.62 * (f * PI).sin(),
            p.1 + 1.74 * (f * PI).sin() * k,
            p.2,
        )
    };
    let way = [0., 0.17, 0.365, 0.555, 0.745, 0.893, 0.968];
    for (j, pair) in way.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let radius = [1.44, 1.23, 1.05, 0.84, 0.60, 0.39][j] * k.sqrt();
        let (p, q) = (bend(a), bend(b));
        tube(
            m,
            skin,
            if fine { 7 } else { 4 },
            if fine { 9 } else { 5 },
            slot as f32,
            |t| {
                let u = t * 1.12 - 0.05;
                let lip = bell((t - 0.8) / 0.123);
                let taper = 0.99 + 0.13 * lip - 0.22 * u - 0.34 * bell((t - 1.) / 0.107);
                (
                    p.lerp(q, u),
                    radius * taper,
                    0.69 + 0.34 * (t * PI).sin() + 0.16 * lip,
                    a + (b - a) * u,
                )
            },
        );
        if j < 4 {
            for offset in [-0.24, 0.21] {
                let base = p.lerp(q, 0.72) + V(offset, -0.57, s * 0.18) * radius;
                let tip = base + V(-0.49, -1.12, 0.66 * s) * radius;
                tube(m, skin, 2, 3 + d, slot as f32, |t| {
                    (
                        base.lerp(tip, t),
                        radius * 0.26 * (1. - t),
                        0.92 - 0.48 * t,
                        a + (b - a) * 0.72,
                    )
                });
            }
        }
    }
    for j in [-1., 0., 1.] {
        let p = bend(0.957);
        let end = foot + V(j * 0.44, 0.06 * j.abs(), -s * 0.12 * j.abs());
        tube(m, skin, 3 + d, 3 + d, slot as f32, |t| {
            (
                p.lerp(end, t) + V(0., 0.14 * (PI * t).sin(), 0.),
                0.185 * (1. - t),
                0.72 - 0.34 * t,
                0.957 + 0.043 * t,
            )
        });
    }

    // The outer branch slopes over the walking leg. The posterior edge
    // carries free blades whose tips overlap the following appendage.
    let gill = part(id, Mat::TrilobiteLimb, V(0.394, 0.334, 0.246));
    let at = |u: f32| {
        let rear = ease((-root.0 - 8.) / 20.);
        let mut p = root.lerp(foot, u * (0.75 - 0.46 * rear));
        p.0 += 0.45 - 1.25 * u;
        p.1 = 7.28 - 1.18 * rear + 0.34 * (u * 4.5).sin() - 2.91 * u * u;
        p
    };
    tube(
        m,
        gill,
        10 * d,
        5 * d,
        (crate::abi::TIPS + slot) as f32,
        |t| {
            (
                at(t),
                0.31 + 0.32 * bell((t - 0.61) / 0.38) + 0.27 * bell((t - 0.91) / 0.07)
                    - 0.32 * t.powi(8),
                0.86 + 0.2 * t,
                t,
            )
        },
    );
    let count = if fine { 43 } else { 15 };
    for j in 0..count {
        let a = (j as f32 + 0.5) / count as f32;
        let len = (3.2 + 3.65 * (a * PI).sin()) * k * (1. - 0.54 * ease((-root.0 - 8.) / 20.));
        let w = 0.49 / count as f32;
        m.patch(
            if fine { 4 } else { 1 },
            if fine { 5 } else { 3 },
            |u, v| {
                let b = a + w * (u * 2. - 1.) * (1. - 0.75 * v.powi(6));
                let p = at(b)
                    + V(
                        -len * v,
                        -1.85 * v + 0.22 * (u * PI).sin() - 0.36 * (v * PI).sin(),
                        s * (0.45 + 1.7 * a) * v * k,
                    );
                let n = V(0.26, -1., s * (0.5 - u) * 1.1).unit();
                let mut q = gill.v(p * 0.001, n, (crate::abi::TIPS + slot) as f32, b, v);
                q.tint = q.tint * (0.83 + 0.21 * v + 0.081 * (j as f32 * 2.63).sin());
                q
            },
        );
    }
}

pub(super) fn feeler(front: bool, s: f32, u: f32) -> V {
    let f = if front { 1. } else { -1. };
    let base = V(f * 31.7, 4.53, s * 4.45);

    let fan = if front {
        29. * u + 3.6 * (u * 4.1).sin()
    } else {
        14.5 * u + 1.97 * (u * 4.8).sin()
    };
    let y = if front {
        -1.58 * u + 1.12 * (6.3 * u).sin() - 1.62 * (3.2 * u).sin()
    } else {
        -2.34 * u - 0.65 * (7.2 * u).sin()
    };
    base + V(
        f * (52.1 * u - 2.2 * u * u),
        y,
        s * (fan + s * 2.46 * u * u),
    )
}

fn flagellum(m: &mut Mesh, skin: Skin, s: f32, front: bool, fine: bool) {
    let f = if front { 1. } else { -1. };
    let slot = (2 * crate::abi::TIPS + if front { 0 } else { 2 } + usize::from(s > 0.)) as f32;
    let base = V(f * 31.7, 4.53, s * 4.45);
    pod(
        m,
        Skin {
            mat: Mat::Trilobite as u8,
            ..skin
        },
        base,
        V(2.19, 1.22, 1.45),
        12,
    );
    let count = if front { 47 } else { 44 };
    let path = |u: f32| feeler(front, s, u);
    let start = m.vertices.len();
    tube(
        m,
        skin,
        count * if fine { 6 } else { 3 },
        if fine { 10 } else { 6 },
        slot,
        |u| {
            let a = (u * count as f32).fract();
            let radius = (0.77 - 0.69 * u.powf(0.78))
                * (0.83 + 0.13 * ease(a * 7.) + 0.11 * bell((a - 0.73) / 0.19));
            (
                path(u),
                radius,
                0.68 + 0.28 * ease(a * 6.) + 0.22 * bell((a - 0.72) / 0.16),
                u,
            )
        },
    );
    if fine {
        for j in 4..count {
            let u = (j as f32 + 0.73) / count as f32;
            let p = path(u);
            let hair = V(
                -0.56 * f,
                0.46 * (j as f32 * 2.12).sin(),
                s * (1.82 - 0.91 * u),
            );
            tube(m, skin, 2, 3, slot, |t| {
                (p + hair * t, 0.063 * (1. - t), 1.1, u)
            });
        }
    }
    // Centreline Z for rotating the bristles and tube cross section in Metal.
    for v in &mut m.vertices[start..] {
        v.motion = path(v.uv[1]).2 * 0.001;
    }
}

pub(super) fn build(m: &mut Mesh, skin: Skin, fine: bool) {
    let id = skin.animal as usize;
    let belly = part(id, Mat::Trilobite, V(0.275, 0.209, 0.158));
    // Axial sternites under the softer central body. A median food groove
    // runs between the limb bases into the rear-facing hypostome.
    let start = m.vertices.len();
    // End the lining just behind the last leg bases, before the axial
    // furrow turns across the rear of the shield.
    pod(m, belly, V(2.5, 8.3, 0.), V(32.5, 2.4, 5.84), 32);
    super::bind_lining(m, start);
    for i in 0..PAIRS {
        let start = m.vertices.len();
        let p = limb(2 * i).root;
        pod(m, belly, V(p.0, 6.65, 0.), V(2.35, 1.17, 4.61), 12);
        for j in 0..2 {
            leg(m, skin, 2 * i + j, fine);
        }
        super::bind(m, start, plate(i));
    }
    let oral = part(id, Mat::Trilobite, V(0.472, 0.355, 0.227));
    pod(m, oral, V(33.6, 6.23, 0.), V(6.63, 2.16, 4.70), 28);
    pod(
        m,
        part(id, Mat::Trilobite, V(0.129, 0.088, 0.067)),
        V(28.2, 4.97, 0.),
        V(1.47, 0.81, 2.29),
        20,
    );
    for s in [-1., 1.] {
        pod(m, oral, V(30.9, 5.71, 2.75 * s), V(3.85, 1.21, 1.37), 18);
        for front in [false, true] {
            let start = m.vertices.len();
            flagellum(
                m,
                part(id, Mat::TrilobiteLimb, V(0.391, 0.302, 0.196)),
                s,
                front,
                fine,
            );
            if !front {
                super::bind(m, start, super::TAIL);
            }
        }
    }
}
