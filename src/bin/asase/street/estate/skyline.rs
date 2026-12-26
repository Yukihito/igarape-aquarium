//! Beyond the shared green, three staggered rows of low flats. Only the
//! silhouettes need depth at this distance. The window and balcony fronts
//! are quads, seen from the walk or reflected in the water.
use super::{BAY, FRONT, Mesh, Rng, STOREY, Skin, V, Wing, block, place, window};
use std::f32::consts::TAU;

fn panel(m: &mut Mesh, skin: Skin, base: V, width: f32, height: f32) {
    m.patch(1, 1, |u, v| {
        skin.v(base + V(width * (u - 0.5), height * v, 0.), FRONT, u, v, 0.)
    });
}

fn building(m: &mut Mesh, site: &Wing, floors: usize, style: f32, tank: bool, rng: &mut Rng) {
    let start = m.vertices.len();
    let flats = style < 0.47;
    let (bay, storey) = if flats { (BAY, STOREY) } else { (3.84, 2.88) };
    let half = bay * site.bays as f32 * 0.5;
    let top = storey * floors as f32;
    let paint = if flats {
        V(0.865, 0.835, 0.77)
    } else {
        let palette = [
            V(0.68, 0.605, 0.54),
            V(0.78, 0.76, 0.71),
            V(0.65, 0.67, 0.68),
            V(0.77, 0.735, 0.66),
        ];
        palette[(rng.f() * palette.len() as f32) as usize]
    };
    let wall = Skin::new(1, paint);
    let trim = Skin::new(1, V(0.53, 0.54, 0.54));
    let front = if flats { 0. } else { 5. };
    let depth = if flats { 4.3 } else { 5. };
    block(
        m,
        V(0., top * 0.5, front - depth - 0.04),
        V(half, top * 0.5, depth),
        wall,
    );
    block(
        m,
        V(0., top + 0.14, front - depth + 0.6),
        V(half + 0.17, 0.14, depth + 0.84),
        wall,
    );
    if style < 0.83 {
        let h = if flats { 0.74 } else { 0.96 };
        block(m, V(half * 0.5, top + h, -2.1), V(1.85, h, 1.85), wall);
    }
    if !flats && tank {
        block(m, V(-0.38 * half, top + 0.4, 0.), V(1.1, 0.4, 1.), trim);
        block(
            m,
            V(-0.38 * half, top + 1.52, 0.),
            V(0.85, 0.77, 0.85),
            wall,
        );
    }
    let mut curtains = Rng::new(site.seed);
    for floor in 0..floors {
        let y = floor as f32 * storey;
        for col in 0..site.bays {
            let x = (col as f32 + 0.5) * bay - half;
            let base = V(x, y, front);
            if flats {
                let flip = col % 2 != 0;
                window(
                    m,
                    base,
                    (curtains.f() * 16.) as u32,
                    flip,
                    curtains.range(0.91, 1.04),
                );
                let side = if flip { -1. } else { 1. };
                panel(m, wall, base + V(side * 1.48, 0., 1.1), 2.44, 1.05);
                panel(
                    m,
                    Skin::new(24, paint),
                    base + V(-side * 1.22, 0., 1.1),
                    2.96,
                    1.05,
                );
            } else {
                let glass = Skin::new(1, V(0.36, 0.4, 0.45) * rng.range(0.9, 1.58));
                for side in [-1., 1.] {
                    panel(m, glass, base + V(0.565 * side, 0.95, 0.), 0.99, 1.32);
                }
            }
        }
        let height = if flats {
            0.18
        } else if style > 0.72 {
            0.88
        } else {
            0.22
        };
        panel(m, wall, V(0., y, front + 1.12), half * 2., height);
    }
    if flats || style > 0.72 {
        for col in 0..=site.bays {
            panel(
                m,
                wall,
                V(col as f32 * bay - half, 0., front + 1.16),
                0.17,
                top,
            );
        }
    }
    place(m, start, site);
}

pub(super) fn build(m: &mut Mesh) {
    let mut rng = Rng::new(12810);
    for (distance, count) in [(318., 41), (235., 32), (161., 25)] {
        for i in 0..count {
            let a = TAU * (i as f32 + rng.f() * 0.24) / count as f32;
            let (s, c) = a.sin_cos();
            let centre = V(s, 0., -c) * (distance + rng.range(-10., 10.));
            let angle = a + rng.range(-0.89, 0.78);
            let floors = if distance > 200. {
                rng.range(4.1, 8.96)
            } else {
                rng.range(3.7, 7.33)
            } as usize;
            let bays = rng.range(4.1, 8.96) as usize;
            let site = Wing {
                centre,
                angle,
                bays,
                seed: 234 + i * 359,
            };
            let style = rng.f();
            building(m, &site, floors, style, i % 3 == 0, &mut rng);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skyline_stays_beyond_the_flats_and_inside_the_far_plane() {
        let mut m = Mesh::default();
        build(&mut m);
        let mut sectors = [false; 24];
        for v in &m.vertices {
            // Walking and leaning can move the eye about 12 m from centre.
            assert!(v.p.len() + 12. < 400.);
            assert!(v.p.0.hypot(v.p.2) > 130.);
            assert!((0.0..26.0).contains(&v.p.1));
            let a = v.p.0.atan2(-v.p.2).rem_euclid(TAU);
            sectors[(a * 24. / TAU) as usize % 24] = true;
        }
        assert!(sectors.iter().all(|occupied| *occupied));
    }
}
