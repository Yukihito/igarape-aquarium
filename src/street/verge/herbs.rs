//! Replace the nearest crossed sprays with bending blades and leafy stems.
//! Keep the original clump locations, species patches and wind anchors.
use super::{EDGE, Mesh, Rng, Spray, TAU, V, wind_anchor};
use crate::scene::Material as Mat;

pub(super) fn grow(m: &mut Mesh, spray: &mut Spray, rng: &mut Rng) {
    let d = spray.base.0.abs() - EDGE;
    if spray.tile == super::BROADLEAF || d > 1.08 || spray.base.2.abs() > 11. {
        return;
    }
    let grass = spray.tile == 0;
    let bamboo = spray.tile == 3;
    let h = spray.stem.len();
    let anchor = wind_anchor(spray.base);
    let start = m.vertices.len();
    let phase = rng.range(0., TAU);
    let count = if grass {
        22
    } else if bamboo {
        12
    } else {
        15
    };
    let count = if d > 0.78 { count * 3 / 4 } else { count };
    let tint = if grass {
        V(0.49, 0.589, 0.22)
    } else if bamboo {
        V(0.398, 0.604, 0.145)
    } else {
        V(0.36, 0.558, 0.191)
    };
    for i in 0..count {
        let tier = (i as f32 + rng.f()) / count as f32;
        let (s, c) = (phase + i as f32 * 2.4 + rng.range(-0.37, 0.37)).sin_cos();
        let radial = V(s, 0., c);
        let side = radial.cross(V::UP);
        let (root, dir, arch, width) = if grass {
            let rise = h * (1.14 - 0.68 * tier) * rng.range(0.8, 1.18);
            let spread = spray.width * (0.048 + 0.39 * tier);
            (
                spray.base + radial * (0.068 * h * tier),
                V::UP * rise + radial * spread,
                h * (0.06 + 0.26 * tier),
                rng.range(0.007, 0.019) * h,
            )
        } else {
            let base = spray.base + spray.stem * (0.21 + 0.76 * tier);
            let l = h * rng.range(0.29, 0.48) * (1.16 - 0.57 * tier);
            let rise = rng.range(-0.37, 0.32) + 0.61 * tier;
            (
                base,
                (radial + V::UP * rise) * l,
                l * rng.range(0.12, 0.34),
                l * if bamboo {
                    rng.range(0.073, 0.123)
                } else {
                    rng.range(0.18, 0.29)
                },
            )
        };
        let lean = rng.range(-0.21, 0.21);
        let roll = rng.range(-0.72, 0.72);
        let skin =
            Mat::ShootLeaf.skin(tint * spray.tint.0 * rng.range(0.73, 1.14) * (0.84 + 0.16 * tier));
        m.patch(
            if grass { 1 } else { 2 },
            if grass { 5 } else { 6 },
            |u, v| {
                let x = 2. * u - 1.;
                let shape = if grass {
                    (1. - v * v) * (0.78 + 0.55 * v)
                } else {
                    (v * TAU * 0.5).sin().max(0.) * (1.18 - 0.54 * v)
                };
                let tangent =
                    (dir + V::UP * (4. * arch * (1. - 2. * v)) + side * (2. * lean * arch * v))
                        .unit();
                let across = (side + side.cross(tangent) * (roll * v)).unit();
                let normal = across.cross(tangent).unit();
                let fold = if grass { 0. } else { 0.24 };
                let p = root
                    + dir * v
                    + V::UP * (4. * arch * v * (1. - v))
                    + side * (lean * arch * v * v)
                    + (across * x + normal * (fold * x.abs())) * (width * shape.max(0.018));
                let n = (normal - across * (fold * x)).unit();
                skin.v(p, n, 2. + u, v, 0.)
            },
        );
    }
    if !grass {
        super::rod(
            m,
            Mat::ShootLeaf.skin(tint * 0.75),
            spray.base,
            spray.base + spray.stem,
            h * 0.009,
            h * 0.002,
            5,
        );
    }
    for v in &mut m.vertices[start..] {
        v.jaw_gill = anchor;
        v.motion = (v.p.1 - spray.base.1).max(0.);
        if v.uv[0] < 2. {
            v.uv[0] += 2.;
        }
    }
    spray.width = 0.;
}

#[cfg(test)]
#[test]
fn only_close_clumps_have_individual_blades_and_shared_roots() {
    let mut rng = Rng::new(72);
    let mut m = Mesh::default();
    for (tile, d, near) in [
        (0, 0.4, true),
        (1, 0.6, true),
        (3, 1., true),
        (2, 0.3, false),
        (0, 1.8, false),
    ] {
        let base = V(EDGE + d, 0.04, 2.);
        let mut clump = Spray {
            base,
            stem: V::UP * 0.24,
            width: 0.32,
            tile,
            tint: V::UP,
        };
        let start = m.vertices.len();
        grow(&mut m, &mut clump, &mut rng);
        assert_eq!(clump.width == 0., near);
        let verts = &m.vertices[start..];
        assert_eq!(verts.len() > 100, near);
        for v in verts {
            assert_eq!(v.jaw_gill, [base.0, base.2]);
            assert_eq!(v.motion, (v.p.1 - base.1).max(0.));
            assert!(v.uv[0] >= 2.);
        }
    }
}
