//! Paired appendages around the ventral food basin. Offsets are relative to
//! each organ's working tip; the renderer shares those tips with the morsel.
use super::{MOUTH_CUTICLE, Mesh, PI, Skin, TAU, V};

pub(super) const LIP: u8 = 26;

struct Lobe {
    root: V,
    bend: V,
    width: f32,
    depth: f32,
    hairs: usize,
}

// Outside to inside: third, second and first maxillipeds, maxillary comb,
// and mandible. Positive Z is outward on the near half of the animal.
const LOBES: [Lobe; 5] = [
    Lobe {
        root: V(-0.116, 0.039, -0.008),
        bend: V(-0.067, -0.045, 0.027),
        width: 0.006,
        depth: 0.006,
        hairs: 5,
    },
    Lobe {
        root: V(-0.065, 0.038, 0.003),
        bend: V(-0.039, -0.043, 0.022),
        width: 0.010,
        depth: 0.006,
        hairs: 8,
    },
    Lobe {
        root: V(-0.057, 0.037, -0.007),
        bend: V(-0.024, -0.013, 0.014),
        width: 0.010,
        depth: 0.005,
        hairs: 11,
    },
    Lobe {
        root: V(-0.036, 0.027, 0.003),
        bend: V(-0.024, -0.012, 0.009),
        width: 0.008,
        depth: 0.005,
        hairs: 9,
    },
    Lobe {
        root: V(-0.027, 0.018, 0.013),
        bend: V(-0.008, -0.009, 0.013),
        width: 0.008,
        depth: 0.006,
        hairs: 0,
    },
];

pub(super) fn appendages(mesh: &mut Mesh, animal: i16, index: usize, side: f32) {
    for (part, lobe) in LOBES.iter().enumerate() {
        let skin = Skin {
            mat: MOUTH_CUTICLE,
            animal,
            tint: V(index as f32, side, part as f32),
        };
        let along = |t: f32| lobe.root * ((1. - t) * (1. - t)) + lobe.bend * (2. * t * (1. - t));
        let mirror = |p: V| V(p.0, p.1, p.2 * side);
        let vertex = |p, n, t, hair| skin.v(mirror(p), mirror(n), t, hair, t * t * (3. - 2. * t));
        let section = |t: f32| {
            let axis = ((lobe.bend - lobe.root) * (1. - t) - lobe.bend * t).unit();
            let up = V(0., 0., 1.).cross(axis).unit();
            (axis.cross(up), up)
        };
        let radius = |t: f32| (0.54 + 0.64 * (PI * t).sin()) * (1. - t.powi(8)).sqrt();
        mesh.patch(10, 16, |u, t| {
            let (z, y) = section(t);
            let (sn, cs) = (TAU * u).sin_cos();
            let offset = (z * (lobe.width * cs) + y * (lobe.depth * sn)) * radius(t);
            vertex(
                along(t) + offset,
                (z * (cs / lobe.width) + y * (sn / lobe.depth)).unit(),
                t,
                0.,
            )
        });
        for k in 0..lobe.hairs {
            let a = k as f32 / lobe.hairs as f32;
            let t = 0.46 + 0.51 * a;
            let (z, _) = section(t);
            let root = along(t) - z * (lobe.width * radius(t) * 0.86);
            let length = 0.007 + 0.006 * (PI * a).sin();
            mesh.patch(5, 3, |u, v| {
                let (sn, cs) = (u * TAU).sin_cos();
                let n = V(cs, sn, 0.);
                let p = root
                    + V(length * v * 0.64, length * v * v * 0.30, -length * v)
                    + n * (0.00135 * (1. - 0.94 * v));
                vertex(p, n, t, 1.)
            });
        }
    }
}

pub(super) fn claw_brush(mesh: &mut Mesh, claw: Skin, slot: f32, finger: f32) {
    for i in -2..=2 {
        let spread = i as f32 * 0.5;
        mesh.patch(5, 3, |u, t| {
            let (sn, cs) = (TAU * u).sin_cos();
            let mut v = claw.v(V(cs, sn, spread), V::UP, slot, 4., 0.0012 * (1. - 0.94 * t));
            v.jaw_gill = [finger, t];
            v
        });
    }
}
