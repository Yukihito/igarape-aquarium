//! Tall dorsal and anal fans, plus the two trailing pelvic rays.
use super::fins::membrane;
use super::{Mesh, Skin, Species, V, flank};
use std::f32::consts::TAU;

pub(super) fn median(mesh: &mut Mesh, id: usize, pigment: f32) {
    let skin = Skin {
        mat: 8,
        animal: id as i16,
        tint: V(Species::Angel.material() as f32, 0., pigment),
    };
    // Fan the rays back from just inside the flank contour. The ray
    // reaching the high point starts well forward of the trailing margin.
    for side in [1., -1.] {
        let dorsal = side > 0.;
        let edge = if dorsal {
            [
                (0.17, 0.35),
                (0.106, 0.386),
                (0.034, 0.422),
                (-0.085, 0.53),
                (-0.237, 0.657),
                (-0.382, 0.755),
                (-0.344, 0.596),
                (-0.326, 0.452),
                (-0.346, 0.329),
                (-0.39, 0.205),
                (-0.442, 0.074),
            ]
        } else {
            [
                (0.104, 0.30),
                (0.036, 0.328),
                (-0.061, 0.391),
                (-0.167, 0.486),
                (-0.284, 0.603),
                (-0.406, 0.704),
                (-0.365, 0.53),
                (-0.353, 0.387),
                (-0.367, 0.284),
                (-0.412, 0.198),
                (-0.448, 0.103),
            ]
        };
        membrane(
            mesh,
            skin,
            26,
            14,
            |u| {
                let q = u * (edge.len() - 1) as f32;
                let i = (q as usize).min(edge.len() - 2);
                let outer = |j: usize| V(edge[j].0, side * edge[j].1, 0.);
                let t = q - i as f32;
                // Round the shoulder and hollow trailing margin separately,
                // keeping the longest ray sharp at their junction.
                let a = outer(i);
                let b = outer(i + 1);
                let start = if i == 0 || i == 5 {
                    b - a
                } else {
                    (b - outer(i - 1)) * 0.5
                };
                let end = if i == 4 || i == 9 {
                    b - a
                } else {
                    (outer(i + 2) - a) * 0.5
                };
                let rim = a.lerp(b, t * t * (3. - 2. * t))
                    + (start * (1. - t) - end * t) * (t * (1. - t));
                let x = if dorsal {
                    0.176 - 0.594 * u
                } else {
                    0.118 - 0.536 * u
                };
                let (height, _, mid) = flank(x + 0.51, Species::Angel);
                let root = V(x, mid + side * (height - 0.038), 0.);
                (root, rim)
            },
            |p| {
                let (height, _, mid) = flank(p.0 + 0.51, Species::Angel);
                side * (p.1 - mid) - height
            },
        );
    }
}

pub(super) fn pelvic(mesh: &mut Mesh, id: usize, phase: f32) {
    let skin = Skin {
        mat: 8,
        animal: id as i16,
        tint: V(Species::Angel.material() as f32, 3., phase),
    };
    // A narrow blade tapers into a round thread visible even head-on.
    // Metal bends each cross-section around the same fixed attachment.
    for side in [-1., 1.] {
        mesh.patch(8, 32, |u, t| {
            let (s, c) = (TAU * u).sin_cos();
            let radius = 0.0039 + 0.005 * (1. - t) - 0.0025 * t.powi(6);
            let width = radius + 0.017 * (1. - t).powi(6);
            let p = V(0.182 + width * c, -0.177, side * 0.052 + radius * s);
            skin.v(p, V(c / width, 0., s / radius).unit(), u, t, side)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_fans_start_under_the_skin_and_share_their_fishs_pigment() {
        let mut body = Mesh::default();
        let shoal = super::super::Shoal::new(&mut body);
        let mut fins = Mesh::default();
        shoal.build_translucent_fins(&mut fins);
        for id in shoal.group(Species::Angel) {
            let pigment = body
                .vertices
                .iter()
                .find(|v| v.animal == id as f32 && v.material == 7.)
                .unwrap()
                .tint
                .0;
            for side in [-1., 1.] {
                let mut span = 0_f32;
                for v in fins
                    .vertices
                    .iter()
                    .filter(|v| v.animal == id as f32 && v.tint.1 == 0. && side * v.p.1 > 0.)
                {
                    assert_eq!(v.tint.2, pigment);
                    if v.uv[1] == 0. {
                        assert!(v.motion < 0.);
                    }
                    span = span.max(v.motion);
                }
                assert!(span > 0.3);
            }
        }
    }
}
