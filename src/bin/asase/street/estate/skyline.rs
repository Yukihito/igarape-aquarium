//! Low flats beyond the shared green. The site plan follows the parallel
//! rows and diagonal boundaries of Chiba Saiwaicho, at the scale of this walk.
//! https://www.ichiura.co.jp/projects/1156/
use super::{BAY, Mesh, Rng, STOREY, Skin, V, Wing, block, place, window};
use std::f32::consts::FRAC_PI_4;

// Plan coordinates in metres. The long axis follows the small block
// beyond the bend. Positive local Z is the sunny balcony side.
const AXIS: f32 = 0.29;
const DEPTH: f32 = 5.;

struct Court {
    centre: (f32, f32),
    turn: f32,
    columns: usize,
    rows: usize,
    bays: usize,
    floors: usize,
    paint: V,
}

const WHITE: V = V(0.865, 0.835, 0.77);
const STONE: V = V(0.745, 0.74, 0.71);
const SAND: V = V(0.79, 0.745, 0.68);

impl Court {
    const fn new(
        centre: (f32, f32),
        turn: f32,
        grid: (usize, usize),
        bays: usize,
        floors: usize,
        paint: V,
    ) -> Self {
        Self {
            centre,
            turn,
            columns: grid.0,
            rows: grid.1,
            bays,
            floors,
            paint,
        }
    }

    fn sites(&self) -> impl Iterator<Item = Wing> + '_ {
        let (x, z) = self.centre;
        let seed = (u64::from(x.to_bits()) << 32) | u64::from(z.to_bits());
        let (s, c) = AXIS.sin_cos();
        let centre = V(c * x - s * z, 0., s * x + c * z);
        let angle = AXIS + self.turn;
        let (s, c) = angle.sin_cos();
        // End-to-end gaps serve paths. Leave a deeper sunlit garden
        // between rows, increasing the setback with building height.
        let along = V(c, 0., s) * (self.bays as f32 * BAY + 15.);
        let across = V(-s, 0., c) * (2. * DEPTH + 2. * self.floors as f32 * STOREY);
        (0..self.rows).flat_map(move |row| {
            (0..self.columns).map(move |col| {
                let u = col as f32 - (self.columns - 1) as f32 * 0.5;
                let v = row as f32 - (self.rows - 1) as f32 * 0.5;
                Wing {
                    centre: centre + along * u + across * v,
                    angle,
                    bays: self.bays,
                    seed: seed ^ (row * self.columns + col) as u64,
                }
            })
        })
    }
}

// Gaps between groups continue the greenways. Only the outer corners
// turn, and the whole court turns together.
const COURTS: [Court; 12] = [
    Court::new((-91., -220.), 0., (2, 4), 8, 5, WHITE),
    Court::new((64., -206.), 0., (3, 3), 7, 6, STONE),
    Court::new((-63., 222.), 0., (3, 4), 7, 6, STONE),
    Court::new((92., 205.), 0., (2, 3), 8, 5, WHITE),
    Court::new((-228., -78.), 0., (3, 4), 7, 5, WHITE),
    Court::new((-205., 82.), 0., (2, 4), 8, 6, SAND),
    Court::new((204., -81.), 0., (2, 4), 8, 6, STONE),
    Court::new((225., 81.), 0., (3, 4), 7, 6, WHITE),
    Court::new((-222., -222.), -FRAC_PI_4, (2, 3), 7, 6, STONE),
    Court::new((225., -225.), FRAC_PI_4, (2, 3), 7, 5, WHITE),
    Court::new((-228., 228.), FRAC_PI_4, (2, 3), 7, 5, WHITE),
    Court::new((231., 231.), -FRAC_PI_4, (2, 3), 7, 6, SAND),
];

fn panel(m: &mut Mesh, skin: Skin, base: V, width: f32, height: f32) {
    let normal = V(0., 0., base.2.signum());
    m.patch(1, 1, |u, v| {
        skin.v(
            base + V(width * (u - 0.5), height * v, 0.),
            normal,
            u,
            v,
            0.,
        )
    });
}

fn building(m: &mut Mesh, site: &Wing, court: &Court) {
    let start = m.vertices.len();
    let half = BAY * site.bays as f32 * 0.5;
    let top = STOREY * court.floors as f32;
    let wall = Skin::new(1, court.paint);
    let trim = Skin::new(1, court.paint * 0.88);
    block(m, V::UP * (top * 0.5), V(half, top * 0.5, DEPTH), wall);
    block(
        m,
        V(0., top + 0.14, 0.55),
        V(half + 0.17, 0.14, DEPTH + 0.89),
        trim,
    );
    block(
        m,
        V(half * 0.5, top + 0.88, -2.1),
        V(1.85, 0.88, 1.85),
        wall,
    );

    // Retain the real aspect of each block. From the opposite side
    // of the green we see stairwells instead of more balconies. The
    // walk and its mirror are within 12 m of the origin in plan.
    let (s, c) = site.angle.sin_cos();
    let facing = site.centre.dot(V(s, 0., -c));
    let balconies = facing > -12.;
    let stairs = facing < 12.;
    let mut rng = Rng::new(site.seed);
    for floor in 0..court.floors {
        let y = floor as f32 * STOREY;
        for col in 0..site.bays {
            let x = (col as f32 + 0.5) * BAY - half;
            if balconies {
                let flip = col % 2 != 0;
                let base = V(x, y, DEPTH + 0.04);
                window(m, base, (rng.f() * 16.) as u32, flip, rng.range(0.91, 1.04));
                let side = if flip { -1. } else { 1. };
                panel(m, wall, base + V(side * 1.48, 0., 1.1), 2.44, 1.05);
                panel(
                    m,
                    Skin::new(24, court.paint),
                    base + V(-side * 1.22, 0., 1.1),
                    2.96,
                    1.05,
                );
            }
            if stairs {
                let glass = Skin::new(1, V(0.36, 0.4, 0.45) * rng.range(0.92, 1.38));
                let base = V(x, y, -DEPTH - 0.04);
                for side in [-1., 1.] {
                    panel(m, glass, base + V(0.565 * side, 0.95, 0.), 0.99, 1.32);
                }
                if col % 2 == 0 && col + 1 < site.bays {
                    panel(m, glass, base + V(BAY * 0.5, 0.18, 0.), 1.22, 1.75);
                }
            }
        }
        if balconies {
            panel(m, wall, V(0., y, DEPTH + 1.17), half * 2., 0.18);
        }
    }
    if balconies {
        // Close the balcony ends when looking down a row.
        for side in [-1., 1.] {
            block(
                m,
                V(side * half, top * 0.5, DEPTH + 0.6),
                V(0.085, top * 0.5, 0.63),
                wall,
            );
        }
        for col in 1..site.bays {
            panel(
                m,
                wall,
                V(col as f32 * BAY - half, 0., DEPTH + 1.21),
                0.17,
                top,
            );
        }
    }
    place(m, start, site);
}

pub(super) fn build(m: &mut Mesh) {
    for court in &COURTS {
        for site in court.sites() {
            building(m, &site, court);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn axes(site: &Wing) -> [V; 2] {
        let (s, c) = site.angle.sin_cos();
        [V(c, 0., s), V(-s, 0., c)]
    }

    fn extent(site: &Wing, axis: V) -> f32 {
        let [along, across] = axes(site);
        along.dot(axis).abs() * (site.bays as f32 * BAY * 0.5 + 0.2)
            + across.dot(axis).abs() * (DEPTH + 1.5)
    }

    #[test]
    fn rows_leave_clear_space_between_roofs_including_diagonal_corners() {
        let sites: Vec<_> = COURTS.iter().flat_map(Court::sites).collect();
        for (i, a) in sites.iter().enumerate() {
            for b in &sites[..i] {
                // Separating axes of the two oriented roof footprints.
                let gap = axes(a)
                    .into_iter()
                    .chain(axes(b))
                    .map(|axis| {
                        (a.centre - b.centre).dot(axis).abs() - extent(a, axis) - extent(b, axis)
                    })
                    .fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    gap >= 8.,
                    "{:?} and {:?} are only {gap} m apart",
                    a.centre,
                    b.centre
                );
            }
        }
    }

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
