//! Pikaia gracilens. Orientation and fin extents follow Mussini et al.
//! (2024), fig. 3F–I. Cross sections, colour and living tissue are inferred.
//! Work in mm. The axial coordinate increases from the head to the tail.
use super::{Mesh, PREY_SLOT, TAU, V, gait::ease, part};
use crate::scene::Material as Mat;

const LENGTH: f32 = 34.;

// Distance, dorsal and ventral contours, half-width. The tail's dorsal
// expansion is continuous with the axial muscles, not a separate fin ray.
const PROFILE: [[f32; 4]; 17] = [
    [0., 0.16, 0.16, 0.],
    [0.24, 0.78, -0.42, 0.56],
    [0.74, 1.04, -0.71, 0.79],
    [1.32, 0.96, -0.84, 0.70],
    [2.1, 1.20, -1.13, 0.77],
    [4.3, 1.63, -1.49, 0.89],
    [6.2, 1.77, -1.68, 0.92],
    [8.5, 1.85, -2.08, 0.96],
    [13., 1.91, -2.32, 0.98],
    [18., 1.85, -2.28, 0.91],
    [21., 1.69, -2.14, 0.82],
    [24., 1.83, -1.99, 0.68],
    [27., 1.93, -1.83, 0.55],
    [30., 1.56, -1.47, 0.39],
    [32., 0.88, -1.11, 0.25],
    [33.5, -0.08, -0.73, 0.11],
    [34., -0.48, -0.48, 0.],
];

fn section(d: f32) -> [f32; 3] {
    let i = (PROFILE.partition_point(|s| s[0] <= d).max(1) - 1).min(PROFILE.len() - 2);
    let a = PROFILE[i];
    let b = PROFILE[i + 1];
    let h = b[0] - a[0];
    let u = ((d - a[0]) / h).clamp(0., 1.);
    std::array::from_fn(|k| {
        let j = k + 1;
        let slope = |i: usize| {
            let l = PROFILE[i.saturating_sub(1)];
            let m = PROFILE[i];
            let r = PROFILE[(i + 1).min(PROFILE.len() - 1)];
            if (m[j] - l[j]) * (r[j] - m[j]) < 0. {
                0.
            } else {
                (r[j] - l[j]) / (r[0] - l[0])
            }
        };
        a[j] + (b[j] - a[j]) * ease(u) + h * u * (1. - u) * ((1. - u) * slope(i) - u * slope(i + 1))
    })
}

fn contour(d: f32, a: f32) -> V {
    // A soft, paired anterior rim around a shallow median cleft.
    let nose = if d < 0.42 { (d * 0.42).sqrt() } else { d };
    let [top, bottom, width] = section(nose);
    let (s, c) = a.sin_cos();
    let keel = ease((d - 6.3) / 2.4);
    let sail = ease((d - 20.3) / 5.9);
    let thin = 1. - 0.83 * keel * ease((-s - 0.42) / 0.47) - 0.77 * sail * ease((s - 0.09) / 0.82);
    let cleft = ease((1.46 - d) / 1.27) * (-17. * (c * width).powi(2)).exp();
    let y = 0.5 * (top + bottom + (top - bottom) * s * (1. - 0.26 * cleft));
    V(17. - d - 0.19 * cleft, y, c * width * thin)
}

// The shader uses the same longitudinal coordinate even on the branching
// filaments so their bases remain welded during swimming and ingestion.
fn surface(
    m: &mut Mesh,
    id: usize,
    tint: V,
    cols: usize,
    rows: usize,
    shape: impl Fn(f32, f32) -> (V, f32),
) {
    let skin = part(PREY_SLOT, Mat::Pikaia, tint);
    let size = 0.001 * (1. - 0.095 * id as f32);
    m.patch(cols, rows, |u, v| {
        let a = TAU * u;
        let (p, layer) = shape(a, v);
        let across =
            shape(a + 0.02, v.clamp(0.003, 0.997)).0 - shape(a - 0.02, v.clamp(0.003, 0.997)).0;
        let along = shape(a, (v + 0.0004).min(1.)).0 - shape(a, (v - 0.0004).max(0.)).0;
        let n = across.unit().cross(along.unit()).unit();
        skin.v(p * size, n, (17. - p.0) / LENGTH, layer, id as f32)
    });
}

// Parallel cross sections along a slender appendage or internal tract.
fn strand(
    m: &mut Mesh,
    id: usize,
    layer: f32,
    tint: V,
    rows: usize,
    curve: impl Fn(f32) -> (V, f32),
) {
    surface(m, id, tint, if rows > 24 { 12 } else { 7 }, rows, |a, v| {
        let (center, r) = curve(v);
        let axis = (curve((v + 0.002).min(1.)).0 - curve((v - 0.002).max(0.)).0).unit();
        let side = V::UP.cross(axis).unit();
        let up = axis.cross(side);
        let (s, c) = a.sin_cos();
        (center + (up * s + side * c) * r, layer)
    });
}

pub(super) fn organs(m: &mut Mesh, id: usize) {
    // Pharyngeal chamber narrowing into a sediment-bearing gut, opening
    // close to the ventral tip. The dorsal cord thickens at the head.
    strand(m, id, 4., V(0.47, 0.35, 0.23), 156, |v| {
        let d = 0.53 + v * 33.37;
        let [top, bottom, w] = section(d);
        let chamber = ease((d - 0.53) / 1.6) * (1. - ease((d - 3.9) / 2.4));
        let y = bottom + (top - bottom) * (0.33 + 0.11 * chamber - 0.14 * ease((d - 20.) / 10.));
        let r = w
            * (0.265
                + 0.28 * chamber
                + 0.034 * (d * 3.6).sin()
                + 0.041 * (d * 1.4).cos()
                + 0.013 * (d * 9.).cos());
        (
            V(17. - d, y + 0.044 * (2.1 * d).sin() * w, 0.),
            r * ease(v * 72.) * ease((1. - v) * 25.),
        )
    });
    strand(m, id, 5., V(0.69, 0.62, 0.45), 112, |v| {
        let d = 0.55 + 32.6 * v;
        let [top, bottom, w] = section(d);
        let y = bottom + (top - bottom) * (0.77 - 0.30 * ease((d - 20.) / 8.));
        let r = w * (0.076 + 0.125 * (-(d - 1.3).powi(2) * 1.4).exp());
        (V(17. - d, y, 0.), r * ease(v * 55.) * ease((1. - v) * 11.))
    });
    for side in [-1., 1.] {
        strand(m, id, 6., V(0.53, 0.45, 0.30), 28, |v| {
            (tentacle(side, v * 0.91), 0.04 * (1. - v * v))
        });
        // The paired traces in fig. 2 connect the bulb to the tentacles.
        strand(m, id, 5., V(0.57, 0.51, 0.38), 12, |v| {
            let root = V(15.85, 0.52, 0.);
            (
                root.lerp(tentacle(side, 0.), v) + V(0., 0.078, 0.) * (v * TAU * 0.5).sin(),
                0.063 - 0.024 * v,
            )
        });
    }
}

fn tentacle(side: f32, v: f32) -> V {
    V(
        16.34 + 1.75 * v - 3.74 * v * v,
        0.15 - 1.98 * v - 0.41 * (4.6 * v + side * 0.12).sin(),
        side * (0.41 + 2.15 * v - 0.6 * v * v),
    )
}

pub(super) fn tissue(m: &mut Mesh, id: usize) {
    surface(m, id, V(0.64, 0.66, 0.58), 40, 196, |a, v| {
        let d = LENGTH * (0.5 - 0.5 * (v * TAU * 0.5).cos());
        (contour(d, a), a.sin())
    });
    for side in [-1., 1.] {
        // Paired cephalic tentacles arch away from the lobes and trail back.
        strand(m, id, 2., V(0.68, 0.61, 0.46), 36, |v| {
            (
                tentacle(side, v),
                (0.145 + 0.018 * (v * 7.2).cos()) * (1. - 0.84 * v) * ease((1. - v) * 14.),
            )
        });
        // Short paired, sometimes bifurcating filaments behind the head.
        for j in 0..10 {
            let t = j as f32 / 9.;
            let d = 1.48 + 4.36 * t + 0.041 * (j as f32 * 1.8 + side).cos();
            let base = contour(d, if side > 0. { 0.51 } else { TAU * 0.5 - 0.51 });
            let variation = (j as f32 * 7.91 + side).sin();
            let h = (0.77 + 0.54 * (t * 3.8 + 0.34).sin()) * (1. + 0.13 * variation);
            let stalk = |v: f32| {
                base + V(
                    -0.72 * v * v - 0.09 * v + 0.095 * v * (v * 7. + t * 8.).sin(),
                    h * (v + 0.13 * v * (v * 4.2 + variation).sin()),
                    side * (-0.17 + 0.57 * v + 0.16 * (v * 5.2 + variation).sin()),
                )
            };
            let tissue = V(0.57, 0.43, 0.35);
            strand(m, id, 3., tissue, 12, |v| {
                (
                    stalk(v),
                    (0.094 + 0.014 * (v * 16. + variation).sin())
                        * (1. - 0.68 * v)
                        * ease((1. - v) * 11.),
                )
            });
            for twig in 0..if j < 7 { 2 } else { 1 } {
                let t = twig as f32;
                strand(m, id, 3., tissue, 8, |v| {
                    (
                        stalk(0.26 + 0.23 * t + 0.37 * v)
                            + V(
                                (0.19 + 0.09 * t) * v,
                                (0.06 + 0.08 * variation) * v,
                                side * 0.17 * v,
                            ),
                        0.042 * (1. - v * v),
                    )
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_tissue_and_internal_tracts_share_the_feeding_axis() {
        for id in 0..3 {
            let mut mesh = Mesh::default();
            organs(&mut mesh, id);
            let core = mesh.vertices.len();
            tissue(&mut mesh, id);
            let length = 0.034 * (1. - 0.095 * id as f32);
            for (i, v) in mesh.vertices.iter().enumerate() {
                assert_eq!(
                    (v.material, v.animal, v.motion),
                    (37., PREY_SLOT as f32, id as f32)
                );
                assert_eq!(v.uv[1] > 3.5, i < core);
                assert!((v.n.len() - 1.).abs() < 0.001, "{i} {:?} {:?}", v.p, v.n);
                assert!((0.0..=1.).contains(&v.uv[0]), "{i} {:?}", v.uv);
                assert!((v.p.0 - length * (0.5 - v.uv[0])).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn body_is_compressed_and_has_a_continuous_posterior_fold() {
        let width = |d| contour(d, 0.).2;
        let depth = |d| contour(d, TAU * 0.25).1 - contour(d, TAU * 0.75).1;
        assert!(width(12.) * 4. < depth(12.));
        assert!(width(27.) < 0.65 * width(12.));
        assert!(depth(27.) > 0.8 * depth(12.));
        assert!(depth(33.9) < 0.2);
    }
}
