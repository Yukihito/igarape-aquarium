//! Thin fins share a ray coordinate with Metal. Integer u marks a support,
//! v runs from the buried base to the free margin. The adipose has no rays.
use super::{Fish, Mesh, Skin, Species, V, angelfish_fins, flank};
use std::f32::consts::{PI, TAU};

// tint.y in water.metal. Pectorals (2) and pelvic filaments (3) have
// their own articulated rigs.
const MEDIAN: f32 = 0.;
const CAUDAL: f32 = 1.;
const PELVIC: f32 = 4.;
const ADIPOSE: f32 = 5.;

pub(super) fn membrane(
    mesh: &mut Mesh,
    skin: Skin,
    intervals: usize,
    rows: usize,
    ray: impl Fn(f32) -> (V, V),
    exposure: impl Fn(V) -> f32,
) {
    let point = |u: f32, v: f32| {
        let (root, tip) = ray(u);
        let span = (tip - root).len();
        // Slightly recessed web between supports. The camber vanishes
        // at both ends so neither the seam nor the silhouette detaches.
        let recess = if intervals == 0 {
            0.
        } else {
            0.005 * (1. - (TAU * u * intervals as f32).cos()) * v.powi(4)
        };
        let bow = 0.05 * span * (PI * u).sin() * (PI * v).sin();
        root.lerp(tip, v - recess) + V(0., 0., bow)
    };
    mesh.patch((2 * intervals).max(10), rows, |u, v| {
        let p = point(u, v);
        let du = point((u + 0.001).min(1.), v) - point((u - 0.001).max(0.), v);
        let dv = point(u, v + 0.001) - point(u, v - 0.001);
        skin.v(p, du.cross(dv).unit(), u * intervals as f32, v, exposure(p))
    });
}

fn caudal(mesh: &mut Mesh, skin: Skin, kind: Species) {
    let (h, _, mid) = flank(0.03, kind);
    let (_, _, axis) = flank(0., kind);
    membrane(
        mesh,
        skin,
        18,
        9,
        |u| {
            let s = 1. - 2. * u;
            let a = s.abs();
            // Spread the rays by angle, not distance along the trailing edge.
            // Keep the deep cleft between the two lobes free of crossed triangles.
            let (length, slope) = match kind {
                Species::Cardinal => (0.171 + 0.123 * a.powf(1.55) - 0.033 * a.powi(11), 0.56),
                // In profile the clear outer rays extend well beyond the
                // oblique bars. Keep a deep fork between the tapered lobes.
                Species::Rummy => (0.149 + 0.174 * a.powf(1.58) - 0.047 * a.powi(10), 0.445),
                Species::Angel => (0.269 + 0.020 * a.powi(2) + 0.077 * a.powi(17), 0.79),
            };
            let spread = 0.74 * h * s;
            let root = V(-0.48, mid + spread, 0.);
            let tip = V(-0.48 - length, axis + spread + s * slope * length, 0.);
            (root, tip)
        },
        |_| 0.,
    );
}

fn tetra(mesh: &mut Mesh, skin: Skin, kind: Species) {
    let cardinal = kind == Species::Cardinal;
    for dorsal in [true, false] {
        let side = if dorsal { 1. } else { -1. };
        let (front, rear, intervals) = match (dorsal, cardinal) {
            (true, true) => (-0.092, -0.220, 9),
            (true, false) => (-0.058, -0.190, 9),
            (false, true) => (-0.186, -0.382, 18),
            (false, false) => (-0.164, -0.357, 16),
        };
        membrane(
            mesh,
            skin,
            intervals,
            6,
            |u| {
                let x = front + (rear - front) * u;
                let (h, _, mid) = flank(x + 0.51, kind);
                let root = V(x, mid + side * (h - 0.012), 0.);
                // High first rays, then a scooped trailing edge. The anal
                // skirt stays low and follows the belly back to the peduncle.
                let tip = if dorsal {
                    let y = if cardinal { 0.230 } else { 0.234 };
                    V(
                        front - 0.108 - 0.084 * u - 0.017 * (1. - (-9. * u).exp()),
                        0.088 + (y - 0.088) * (1. - u).powf(1.65) - 0.018 * (-18. * u).exp(),
                        0.,
                    )
                } else {
                    let lobe = if cardinal { 0.071 } else { 0.086 };
                    V(
                        front - 0.076 - 0.157 * u,
                        -0.050 - 0.034 * (1. - u) - lobe * (-3.7 * u).exp()
                            + 0.012 * (-23. * u).exp(),
                        0.,
                    )
                };
                (root, tip)
            },
            |_| 0.,
        );
    }

    // Small fleshy lobe just ahead of the tail.
    let adipose = Skin {
        tint: V(skin.tint.0, ADIPOSE, skin.tint.2),
        ..skin
    };
    membrane(
        mesh,
        adipose,
        0,
        4,
        |u| {
            let x = -0.316 - 0.042 * u;
            let (h, _, mid) = flank(x + 0.51, kind);
            let tip = V(
                x - 0.031 * u - 0.017 * (PI * u).sin(),
                mid + h + 0.002 + 0.025 * (PI * u).sin(),
                0.,
            );
            (V(x, mid + h - 0.008, 0.), tip)
        },
        |_| 0.,
    );

    let pelvic = Skin {
        tint: V(skin.tint.0, PELVIC, skin.tint.2),
        ..skin
    };
    for side in [-1., 1.] {
        membrane(
            mesh,
            pelvic,
            7,
            5,
            |u| {
                let x = (if cardinal { -0.060 } else { -0.035 }) - 0.032 * u;
                let (h, w, mid) = flank(x + 0.51, kind);
                let root = V(x, mid - 0.86 * h, side * 0.38 * w);
                let tip = V(
                    x - 0.144 + 0.071 * u * u,
                    -0.16 + 0.054 * u,
                    side * (0.078 - 0.046 * u),
                );
                (root, tip)
            },
            |_| 0.,
        );
    }
}

pub(super) fn build_caudal(mesh: &mut Mesh, id: usize, fish: Fish) {
    let skin = Skin {
        mat: 8,
        animal: id as i16,
        tint: V(fish.kind.material() as f32, CAUDAL, fish.phase),
    };
    caudal(mesh, skin, fish.kind);
}

pub(super) fn build_other(mesh: &mut Mesh, id: usize, fish: Fish) {
    if fish.kind == Species::Angel {
        angelfish_fins::median(mesh, id, fish.pigment());
    } else {
        tetra(
            mesh,
            Skin {
                mat: 8,
                animal: id as i16,
                tint: V(fish.kind.material() as f32, MEDIAN, fish.phase),
            },
            fish.kind,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fish::Shoal;

    #[test]
    fn membranes_have_buried_roots_and_do_not_fold_back_over_themselves() {
        let shoal = Shoal::new(&mut Mesh::default());
        for kind in Species::ALL {
            let mut mesh = Mesh::default();
            let id = shoal.group(kind).start;
            build_caudal(&mut mesh, id, shoal.fish[id]);
            build_other(&mut mesh, id, shoal.fish[id]);
            let mut roots = [false; 6];
            for v in &mesh.vertices {
                if v.uv[1] != 0. {
                    continue;
                }
                let (h, w, mid) = flank(v.p.0 + 0.51, kind);
                assert!(((v.p.1 - mid) / h).powi(2) + (v.p.2 / w).powi(2) < 1.);
                let slot = match v.tint.1 {
                    CAUDAL => 0,
                    MEDIAN if v.p.1 > 0. => 1,
                    MEDIAN => 2,
                    PELVIC if v.p.2 > 0. => 3,
                    PELVIC => 4,
                    ADIPOSE => 5,
                    _ => unreachable!(),
                };
                roots[slot] = true;
            }
            assert!(roots[..3].iter().all(|&r| r));
            assert!(roots[3..].iter().all(|&r| r == (kind != Species::Angel)));
            for face in mesh.indices.chunks_exact(3) {
                let a = mesh.vertices[face[0] as usize];
                let b = mesh.vertices[face[1] as usize];
                let c = mesh.vertices[face[2] as usize];
                let cross = (b.p - a.p).cross(c.p - a.p);
                let orientation = if a.tint.1 == CAUDAL || a.p.1 > 0. {
                    -1.
                } else {
                    1.
                };
                assert!(
                    cross.2 * orientation > 0.,
                    "{kind:?} {:?} {:?} {:?} {:?}",
                    a.tint,
                    a.uv,
                    a.p,
                    cross
                );
            }
        }
    }
}
