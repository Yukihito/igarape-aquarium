// Daley & Edgecombe (2014), figs. 10–11, and Moysiuk & Caron (2019),
// supplementary fig. 8. Relief and fit around the appendages are inferred.
use super::{Mesh, Skin, TAU, V, cuticle, part};

const SIDES: usize = 80;
// Radius in the unfolded shield and elevation in mm. The lip rises
// just above a shallow channel, then turns back under the head surface.
const PROFILE: &[(f32, f32)] = &[
    (0., 1.68),
    (0.10, 1.66),
    (0.2, 1.61),
    (0.3, 1.53),
    (0.4, 1.41),
    (0.5, 1.28),
    (0.6, 1.14),
    (0.7, 1.00),
    (0.78, 0.86),
    (0.83, 0.75),
    (0.865, 0.73),
    (0.89, 0.84),
    (0.918, 1.05),
    (0.944, 1.13),
    (0.966, 1.06),
    (0.984, 0.82),
    (0.993, 0.48),
    (1., -0.95),
];

#[derive(Clone, Copy)]
enum Shield {
    Dorsal,
    LateralPair,
}

impl Shield {
    // Wrap the plates around the same sections as the underlying skin.
    // Pitch runs from the crown down to the nose, latitude out to the eyes.
    fn point(self, u: f32, v: f32, height: f32) -> V {
        let (pitch, latitude, h) = match self {
            Self::Dorsal => (
                0.34 + 0.925 * u + (0.155 * u - 0.13) * v * v + 0.06 * u * (1. - u * u),
                0.735 * v * (1. - 0.16 * u + 0.06 * u * u - 0.045 * v.powi(6)),
                height * (0.82 + 0.12 * u - 0.08 * v * v),
            ),
            Self::LateralPair => {
                // Two cheeks cup the appendage bases and join across
                // the front in a narrow neck, with no seam at the midline.
                let lobe = 1. - (-8. * v.powi(4)).exp();
                (
                    1.373 - 0.025 * lobe + u * (0.057 + 0.64 * lobe),
                    1.18 * v,
                    height * (0.39 + 0.41 * lobe),
                )
            }
        };
        let (s, c) = pitch.sin_cos();
        let (l, k) = latitude.sin_cos();
        let x = 0.124 + 0.019 * s * k;
        let V(w, back, belly) = cuticle::section(x);
        let y = c * k;
        let z = l;
        let inv = 1. / y.hypot(z).max(1e-6);
        let p = V(x, y * inv * if y > 0. { back } else { belly }, z * inv * w);
        let out = V(s * k, y, 0.68 * z).unit();
        p + out * (0.001 * h)
    }

    fn build(self, mesh: &mut Mesh, id: usize, tint: V) {
        let material = match self {
            Self::Dorsal => 34,
            Self::LateralPair => 35,
        };
        let skin = part(id, material, tint);
        mesh.grid(SIDES, PROFILE.len() - 1, |col, row| {
            let a = TAU * (col % SIDES) as f32 / SIDES as f32;
            let (s, c) = a.sin_cos();
            let sample = |i: usize| {
                let (r, h) = PROFILE[i];
                self.point(r * c, r * s, h)
            };
            let p = sample(row);
            let (r, h) = PROFILE[row];
            let (u, v) = (r * c, r * s);
            let n = if row == 0 {
                (self.point(0., 0.01, h) - self.point(0., -0.01, h))
                    .unit()
                    .cross(self.point(0.01, 0., h) - self.point(-0.01, 0., h))
                    .unit()
            } else {
                let tangent = self.point(u - 0.002 * s, v + 0.002 * c, h)
                    - self.point(u + 0.002 * s, v - 0.002 * c, h);
                let mut along = (p - sample(row - 1)).unit();
                if row + 1 < PROFILE.len() {
                    along = along + (sample(row + 1) - p).unit();
                }
                tangent.cross(along).unit()
            };
            skin.v(p, n, u, v, 0.)
        });
    }
}

pub(super) fn build(mesh: &mut Mesh, id: usize, tint: V) {
    Shield::Dorsal.build(mesh, id, tint);
    Shield::LateralPair.build(mesh, id, tint);
}

// The first segment emerges under the cheek. Use one continuous mesh
// through the flexible collar and the next segment to keep the joint
// sealed as the paired appendages sweep inward.
pub(super) fn basal_joint(mesh: &mut Mesh, skin: Skin, a: V, b: V, radius: f32) {
    let along = (b - a).unit();
    let side = along.cross(V::UP).unit();
    let up = side.cross(along);
    // Axial distance from the joint, radius, relative pigmentation.
    let cuff = [
        (-0.013, 0.0074, 0.90),
        (-0.008, 0.0080, 0.83),
        (-0.0045, 0.0081, 0.91),
        (-0.0025, 0.00775, 1.),
        (-0.0016, 0.0073, 0.93),
        (-0.0009, 0.00675, 0.75),
        (-0.0004, 0.00643, 0.81),
        (0., radius, 1.),
        ((b - a).len(), radius * 0.82, 1.),
    ];
    mesh.grid(28, cuff.len() - 1, |col, i| {
        let (s, c) = (TAU * (col % 28) as f32 / 28.).sin_cos();
        let (x, r, value) = cuff[i];
        let radial = up * c + side * s;
        let p = a + along * x + radial * r;
        let (x0, r0, _) = cuff[i.saturating_sub(1)];
        let (x1, r1, _) = cuff[(i + 1).min(cuff.len() - 1)];
        let n = (radial * (x1 - x0) - along * (r1 - r0)).unit();
        Skin {
            tint: skin.tint * value,
            ..skin
        }
        .v(p, n, 0., 0., 0.)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::spine;

    #[test]
    fn plates_close_and_turn_back_into_the_head() {
        for shield in [Shield::Dorsal, Shield::LateralPair] {
            let mut mesh = Mesh::default();
            shield.build(&mut mesh, 0, V::default());
            for tri in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                if b.p != a.p {
                    let face = (b.p - a.p).cross(c.p - a.p);
                    assert!(
                        face.dot(a.n + b.n + c.n) > 0.,
                        "folded at {tri:?}, {:?}",
                        a.p
                    );
                }
            }
            for (i, ring) in mesh.vertices.chunks_exact(SIDES + 1).enumerate() {
                assert!(ring[0] == ring[SIDES]);
                for v in ring {
                    assert!((v.n.len() - 1.).abs() < 1e-5);
                    let V(x, y, z) = v.p;
                    let V(w, back, belly) = cuticle::section(x);
                    let height = if y > 0. { back } else { belly };
                    let inside = w > 0. && (y / height).hypot(z / w) < 1.;
                    assert_eq!(inside, i == PROFILE.len() - 1, "row {i} at {:?}", v.p);
                    assert!(x > spine::station(0) && y.abs() < 0.025);
                }
            }
        }
    }
}
