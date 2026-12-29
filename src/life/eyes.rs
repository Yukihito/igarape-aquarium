// Daley & Edgecombe (2014), figs. 1, 4, 9: short, broad stalks and
// suboval to pyriform eyes. The curved lip and its relief are inferred.
use super::{Mesh, TAU, V, part};
use crate::scene::Material as Mat;

const SIDES: usize = 48;
// Axial distance and radius in mm. Negative distances belong to the
// stalk. The last few rows of cuticle cup the base of the visual field.
const PROFILE: &[(f32, f32)] = &[
    (-20., 7.9),
    (-12., 9.10),
    (-9.5, 9.32),
    (-8.4, 9.01),
    (-7.7, 8.26),
    (-7.25, 7.83),
    (-6.8, 7.86),
    (-6.25, 7.62),
    (-5., 6.8),
    (-3.5, 6.48),
    (-2.2, 6.6),
    (-1.1, 6.95),
    (-0.62, 7.03),
    (-0.30, 6.98),
    (0., 6.74),
    (0.24, 6.72),
    (0.55, 6.82),
    (1.6, 7.18),
    (3.1, 7.65),
    (4.8, 8.07),
    (6.6, 8.36),
    (8.4, 8.45),
    (9.9, 8.32),
    (11.4, 7.98),
    (12.8, 7.36),
    (14.1, 6.4),
    (15.2, 5.13),
    (16., 3.67),
    (16.48, 1.94),
    (16.65, 0.),
];
const TIP: usize = PROFILE.len() - 1;

fn point(row: usize, a: f32) -> V {
    let (d, r) = PROFILE[row];
    let (s, c) = a.sin_cos();
    // The lower and rear edges of the cuff reach farther over the eye.
    let sweep = (1. - (d / 11.).powi(2)).max(0.).powi(2);
    // Let the socket follow the front edge of the cheek, receding
    // on the dorsal side where the head curves away from the stalk.
    let socket = ((-d - 3.) / 4.).clamp(0., 1.) * ((d + 20.) / 11.).clamp(0., 1.);
    let x = d + socket * (0.85 * c - 1.42 * s) - sweep * (1.75 * s + 1.1 * c - 0.75 * s * c);
    V(r * c, 0.91 * r * s, x)
}

pub(super) fn stalk(side: f32) -> (V, V) {
    let origin = V(0.127, 0.010, 0.032 * side);
    let axis = V(0.33, 0.35, 0.88 * side).unit();
    (origin, axis)
}

pub(super) fn build(mesh: &mut Mesh, id: usize, side: f32) {
    let skin = part(id, Mat::Eye, V(0.555, 0.49, 0.37));
    let (origin, axis) = stalk(side);
    let forward = V::UP.cross(axis).unit() * side;
    let up = axis.cross(forward) * side;
    let orient = |v: V| forward * v.0 + up * v.1 + axis * v.2;
    // Unfold the meridian from the pole. A unit disk covers the visual
    // field, so there is no singularity or UV seam at the end of the eye.
    let mut arc = [0.; PROFILE.len()];
    for i in (0..TIP).rev() {
        let (x, r) = PROFILE[i];
        let (y, s) = PROFILE[i + 1];
        arc[i] = arc[i + 1] + (y - x).hypot(s - r);
    }
    let rim = PROFILE.partition_point(|&(x, _)| x < 0.);
    mesh.grid(SIDES, TIP, |col, row| {
        let a = TAU * (col % SIDES) as f32 / SIDES as f32;
        let q = point(row, a);
        let n = if row == TIP {
            axis
        } else {
            let mut along = (point(row + 1, a) - q).unit();
            if row != 0 {
                along = along + (q - point(row - 1, a)).unit();
            }
            let across = point(row, a + 0.01) - point(row, a - 0.01);
            orient(across.cross(along).unit())
        };
        let (s, c) = a.sin_cos();
        let radius = arc[row] / arc[rim];
        skin.v(origin + orient(q) * 0.001, n, radius * c, radius * s, 0.)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::cuticle;

    #[test]
    fn roots_are_buried_and_both_eyes_clear_the_head_at_the_lip() {
        for side in [-1., 1.] {
            let mut mesh = Mesh::default();
            build(&mut mesh, 0, side);
            for (i, v) in mesh.vertices.iter().enumerate() {
                let V(x, y, z) = v.p;
                let V(w, back, belly) = cuticle::section(x);
                let h = if y > 0. { back } else { belly };
                let distance = (y / h).hypot(z / w);
                let r = v.uv[0].hypot(v.uv[1]);
                if i <= SIDES {
                    assert!(distance < 0.98);
                } else if r <= 1.001 {
                    assert!(distance > 1.02, "buried lens at {:?}", v.p);
                }
                assert!(v.p.1 < 0.025);
            }
        }
    }

    #[test]
    fn lens_closes_at_pole_and_wraps_without_a_seam() {
        let mut mesh = Mesh::default();
        build(&mut mesh, 0, 1.);
        for (i, ring) in mesh.vertices.chunks_exact(SIDES + 1).enumerate() {
            assert!(ring[0] == ring[SIDES]);
            for v in ring {
                assert!((v.n.len() - 1.).abs() < 1e-5);
                let r = v.uv[0].hypot(v.uv[1]);
                if PROFILE[i].0 == 0. {
                    assert!((r - 1.).abs() < 1e-6);
                }
                if i == TIP {
                    assert_eq!(v.p, ring[0].p);
                    assert_eq!(r, 0.);
                }
            }
        }
    }
}
