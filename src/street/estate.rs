//! The long sides of the flats face the walk across a shared green.
//! Unlike the kerbs they keep a straight baseline beyond the bend.
use super::{Mesh, Rng, Skin, V, block};
use crate::scene::Material as Mat;

mod skyline;

const BAY: f32 = 5.4;
const STOREY: f32 = 2.72;
const FLOORS: usize = 5;
const FRONT: V = V(0., 0., 1.);

struct Wing {
    centre: V, // at the base of the recessed balcony wall
    angle: f32,
    bays: usize,
    seed: u64,
}

const WINGS: [Wing; 3] = [
    Wing {
        centre: V(27., 0., -88.),
        angle: 0.82,
        bays: 12,
        seed: 551,
    },
    Wing {
        centre: V(-30., 0., -92.),
        angle: 0.29,
        bays: 8,
        seed: 315,
    },
    Wing {
        centre: V(37., 0., 74.),
        angle: 2.76,
        bays: 8,
        seed: 413,
    },
];

// A small atlas of actual room-sized bays. Mirror the plan across each
// party wall, while the curtains and condensers vary independently.
fn window(m: &mut Mesh, base: V, tile: u32, flip: bool, tone: f32) {
    let skin = Mat::Window.skin(V(1., 0.993, 0.97) * tone);
    m.patch(1, 1, |u, v| {
        let x = if flip { 1. - u } else { u };
        skin.v(
            base + V((u - 0.5) * BAY, v * STOREY, 0.),
            FRONT,
            ((tile % 4) as f32 + 0.026 + 0.948 * x) * 0.25,
            ((tile / 4) as f32 + 0.962 - 0.91 * v) * 0.25,
            if flip { -1. } else { 1. }, // physical direction of increasing atlas U
        )
    });
}

fn balcony(m: &mut Mesh, base: V, tile: u32, flip: bool, linen: bool, paint: Skin) {
    let side = if flip { -1. } else { 1. };
    // Solid apron under the small window, open railing at the sliding doors.
    block(
        m,
        base + V(1.48 * side, 0.55, 1.09),
        V(1.22, 0.48, 0.066),
        paint,
    );
    let rail = Mat::Railing.skin(V(0.79, 0.78, 0.74));
    m.patch(1, 1, |u, v| {
        rail.v(
            base + V((2.96 * u - 2.70) * side, 0.12 + v * 0.98, 1.085),
            FRONT,
            u,
            v,
            // Project the gaps onto this room. Zero is reserved for
            // the much smaller, flat rail panels in the skyline.
            side * (tile + 1) as f32,
        )
    });
    block(
        m,
        base + V(0., 1.12, 1.09),
        V(0.5 * BAY, 0.033, 0.037),
        paint,
    );
    if linen {
        block(
            m,
            base + V(0., 1.93, 0.88),
            V(BAY * 0.5, 0.018, 0.018),
            Mat::Building.skin(V(0.56, 0.58, 0.60)),
        );
        // A pair of pale towels, hung just inside the rail.
        for (dx, h, w) in [(-1.46, 1.12, 0.91), (-0.54, 0.86, 0.68)] {
            let cloth = Mat::Laundry.skin(V(0.97, 0.965, 0.94));
            m.patch(10, 2, |u, v| {
                let phase = 17. * u + dx;
                let z = 0.88 + 0.053 * phase.sin() * (1. - v);
                let y = 1.93 - (1. - v) * (h + 0.04 * (u - 0.5));
                cloth.v(
                    base + V((dx + w * (u - 0.5)) * side, y, z),
                    V(-0.32 * phase.cos() * side, 0., 1.).unit(),
                    u,
                    v,
                    0.,
                )
            });
        }
    }
}

fn wing(m: &mut Mesh, site: &Wing) {
    let start = m.vertices.len();
    let mut rng = Rng::new(site.seed);
    let half = BAY * site.bays as f32 * 0.5;
    let top = STOREY * FLOORS as f32;
    let white = Mat::Building.skin(V(0.865, 0.835, 0.77));
    let trim = Mat::Building.skin(V(0.66, 0.655, 0.625));
    let end = Mat::Building.skin(V(0.70, 0.69, 0.67));
    block(m, V(0., top * 0.5, -4.32), V(half, top * 0.5, 4.28), end);
    let balconies = m.vertices.len();
    for floor in 0..FLOORS {
        let y = floor as f32 * STOREY;
        block(m, V(0., y + 0.09, 0.56), V(half, 0.09, 0.65), white);
        for col in 0..site.bays {
            let x = (col as f32 + 0.5) * BAY - half;
            let base = V(x, y, 0.);
            let tile = (rng.f() * 16.) as u32;
            let flip = col % 2 != 0;
            window(m, base, tile, flip, rng.range(0.91, 1.04));
            balcony(m, base, tile, flip, rng.f() < 0.085 && floor > 0, white);
        }
    }
    for col in 0..=site.bays {
        let x = col as f32 * BAY - half;
        let width = if col == 0 || col == site.bays {
            0.11
        } else {
            0.065
        };
        block(m, V(x, top * 0.5, 0.58), V(width, top * 0.5, 0.655), white);
        if col % 2 == 0 {
            block(m, V(x, top * 0.5, 1.28), V(0.055, top * 0.5, 0.05), trim);
        }
    }
    // A thin cap, parapet, and a low roof hatch against the sky.
    block(
        m,
        V(0., top + 0.14, -3.65),
        V(half + 0.26, 0.14, 5.06),
        white,
    );
    block(
        m,
        V(0., top + 0.325, -3.65),
        V(half + 0.29, 0.045, 5.09),
        trim,
    );
    block(
        m,
        V(half * 0.47, top + 0.90, -1.80),
        V(1.55, 0.54, 1.05),
        end,
    );

    // Distance behind the slab lip on the soffits and dividing walls.
    // Preserve the signed distance until after interpolation, including
    // on the continuous underside of the roof.
    for v in &mut m.vertices[balconies..] {
        if v.material == Mat::Building.raw() && v.n.2 == 0. && v.n.1 <= 0. {
            v.motion = 1.21 - v.p.2;
        }
    }
    place(m, start, site);
}

fn place(m: &mut Mesh, start: usize, site: &Wing) {
    let (s, c) = site.angle.sin_cos();
    let rotate = |p: V| V(c * p.0 - s * p.2, p.1, s * p.0 + c * p.2);
    for v in &mut m.vertices[start..] {
        // block() uses U for height on its X faces. Keep the top of
        // every painted wall at V=1 for runoff below the coping.
        if v.material == Mat::Building.raw() && v.n.0.abs() > 0.5 {
            v.uv.swap(0, 1);
        }
        v.p = site.centre + rotate(v.p);
        v.n = rotate(v.n);
    }
}

pub(super) fn build(m: &mut Mesh) {
    for site in &WINGS {
        wing(m, site);
    }
    skyline::build(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painted_faces_drain_downwards_on_both_sides_of_a_corner() {
        let mut m = Mesh::default();
        wing(&mut m, &WINGS[0]);
        // The first block is the shell. Check each vertical face after
        // the rotation into the street, including the two end walls.
        for face in m.vertices[..24].chunks_exact(4) {
            if face[0].n.1 == 0. {
                for v in face {
                    assert_eq!(v.uv[1], if v.p.1 > 0. { 1. } else { 0. });
                }
            }
        }
    }

    #[test]
    fn each_balcony_has_one_recessed_window_within_a_single_atlas_tile() {
        for site in &WINGS {
            let mut m = Mesh::default();
            wing(&mut m, site);
            let panes: Vec<_> = m
                .vertices
                .iter()
                .filter(|v| v.material == Mat::Window.raw())
                .collect();
            assert_eq!(panes.len(), 4 * site.bays * FLOORS);
            let rails: Vec<_> = m
                .vertices
                .iter()
                .filter(|v| v.material == Mat::Railing.raw())
                .collect();
            assert_eq!(panes.len(), rails.len());
            for (panel, rail) in panes.chunks_exact(4).zip(rails.chunks_exact(4)) {
                let tile = |uv: [f32; 2]| uv.map(|x| (x * 4.).floor());
                let cell = tile(panel[0].uv);
                let side = panel[0].motion;
                let tangent = V(panel[0].n.2, 0., -panel[0].n.0);
                for (&v, &r) in panel.iter().zip(rail) {
                    assert_eq!(v.motion, side);
                    assert_eq!(r.motion, side * (1. + cell[0] + 4. * cell[1]));
                    let u = (v.uv[0] * 4. - cell[0] - 0.026) / 0.948;
                    let delta = r.p - v.p;
                    assert!((delta.dot(v.n) - 1.085).abs() < 0.0001);
                    assert!((delta.dot(tangent) * side + u * BAY - r.uv[0] * 2.96).abs() < 0.0001);
                    assert!(v.uv.iter().all(|t| (0.0..1.0).contains(t)));
                    assert_eq!(tile(v.uv), cell);
                    assert!((v.p - site.centre).dot(v.n).abs() < 0.0001);
                }
            }
        }
    }
}
