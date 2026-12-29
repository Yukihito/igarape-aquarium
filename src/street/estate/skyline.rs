//! Small groups of parallel flats on separate terraces. The breaks in the
//! skyline suggest valley roads and the low ground along a stream.
use super::{BAY, Mesh, Rng, STOREY, Skin, V, Wing, block, place, window};
use crate::scene::Material as Mat;

const DEPTH: f32 = 5.;
const WHITE: V = V(0.865, 0.835, 0.77);
const STONE: V = V(0.745, 0.74, 0.71);
const SAND: V = V(0.79, 0.745, 0.68);

// Local plan coordinates in metres along a row and across the slope,
// followed by the number of bays and the height of the building pad.
type Plot = (f32, f32, usize, f32);

struct Court {
    origin: (f32, f32),
    degrees: f32,
    floors: usize,
    paint: V,
    plots: &'static [Plot],
}

impl Court {
    const fn new(
        origin: (f32, f32),
        degrees: f32,
        floors: usize,
        paint: V,
        plots: &'static [Plot],
    ) -> Self {
        Self {
            origin,
            degrees,
            floors,
            paint,
            plots,
        }
    }

    fn sites(&self) -> impl Iterator<Item = Wing> + '_ {
        let (x, z) = self.origin;
        let seed = (u64::from(x.to_bits()) << 32) | u64::from(z.to_bits());
        let angle = self.degrees.to_radians();
        let (s, c) = angle.sin_cos();
        self.plots
            .iter()
            .enumerate()
            .map(move |(i, &(u, v, bays, level))| Wing {
                centre: V(x + c * u - s * v, level, z + s * u + c * v),
                angle,
                bays,
                seed: seed ^ i as u64,
            })
    }
}

// Stagger the rows and shorten their ends as the usable land narrows.
// Each group shares its orientation, finish and number of storeys.
// Keep each line of plots on one physical row of the plan.
#[rustfmt::skip]
const COURTS: &[Court] = &[
    // Beyond the bend
    Court::new((-34., -159.), 13., 5, WHITE, &[
        (0., 0., 8, 0.),
        (-12., -39., 8, 2.), (46., -39., 7, 2.),
        (-20., -78., 6, 5.), (33., -78., 7, 5.),
    ]),
    Court::new((74., -142.), -8., 6, STONE, &[
        (0., 0., 7, 0.), (46., 0., 4, 0.),
        (15., -42., 7, 2.), (56., -42., 4, 2.),
    ]),
    Court::new((33., -275.), -23., 6, SAND, &[
        (0., 0., 8, 4.), (59., 0., 8, 4.),
        (-12., -45., 6, 5.), (43., -45., 8, 5.),
    ]),
    Court::new((-119., -137.), -31., 5, WHITE, &[
        (0., 0., 8, 2.),
        (3., -42., 7, 4.), (-41., -42., 4, 4.),
        (6., -84., 5, 6.),
    ]),
    // Across the meadow, two short banks with a gap between them
    Court::new((147., -79.), -77., 6, STONE, &[
        (0., 0., 5, 2.), (42., 0., 4, 2.),
        (-23., 43., 5, 1.),
        (-18., 85., 6, 2.),
    ]),
    Court::new((160., 34.), 77., 6, WHITE, &[
        (0., 0., 8, 0.),
        (-13., -42., 6, 0.), (28., -42., 5, 1.),
        (-11., -84., 6, 3.),
    ]),
    Court::new((138., 83.), -66., 6, SAND, &[
        (0., 0., 4, 1.),
        (-15., 42., 6, 3.),
        (-6., 84., 8, 4.),
    ]),
    Court::new((272., -111.), 43., 6, WHITE, &[
        (0., 0., 7, 1.), (57., 0., 8, 1.),
        (10., 41., 7, 3.),
        (63., 47., 6, 3.),
    ]),
    Court::new((287., 39.), 13., 5, STONE, &[
        (0., 0., 6, 4.), (49., 0., 6, 4.),
        (16., 39., 7, 6.),
        (14., 78., 5, 7.),
    ]),
    // Uphill, leaving a low saddle beyond the road
    Court::new((95., 133.), 161., 5, WHITE, &[
        (0., 0., 8, 0.),
        (-8., -39., 8, 2.), (-58., -39., 5, 2.),
        (-23., -78., 6, 5.), (-71., -78., 6, 5.),
    ]),
    Court::new((16., 165.), -15., 7, STONE, &[
        (0., 0., 5, 1.),
        (-15., 48., 6, 3.), (-58., 48., 4, 2.),
    ]),
    Court::new((-95., 138.), -131., 5, WHITE, &[
        (0., 0., 8, 1.),
        (-11., -40., 8, 3.), (-59., -40., 5, 3.),
        (-35., -80., 6, 5.),
    ]),
    Court::new((12., 271.), 12., 6, WHITE, &[
        (0., 0., 8, 3.), (58., 0., 8, 3.), (-47., 0., 5, 3.),
        (-17., 42., 8, 5.), (36., 42., 7, 5.),
    ]),
    Court::new((-114., 291.), -22., 5, SAND, &[
        (0., 0., 6, 4.),
        (17., 40., 7, 6.),
        (-40., 0., 4, 4.),
    ]),
    // Behind the cut bank
    Court::new((-153., 57.), 44., 6, STONE, &[
        (0., 0., 6, 0.),
        (10., 42., 6, 2.), (-36., 42., 5, 2.),
        (-4., 84., 7, 5.),
    ]),
    Court::new((-160., -21.), 66., 6, WHITE, &[
        (0., 0., 6, 1.), (-48., 0., 6, 1.),
        (-15., 43., 7, 3.), (34., 43., 5, 3.),
    ]),
    Court::new((-267., -42.), -28., 5, SAND, &[
        (0., 0., 7, 2.),
        (-21., 40., 7, 4.),
        (-4., 80., 8, 5.),
    ]),
    Court::new((-252., 128.), 6., 6, WHITE, &[
        (0., 0., 6, 2.),
        (15., 42., 8, 4.), (-44., 42., 8, 4.),
        (10., 84., 6, 5.),
    ]),
    // Outer slopes
    Court::new((-233., -149.), 7., 6, STONE, &[
        (0., 0., 8, 2.), (-54., 0., 7, 2.),
        (13., -43., 7, 3.), (-40., -43., 8, 3.),
    ]),
    Court::new((-159., -269.), -15., 5, WHITE, &[
        (0., 0., 8, 5.), (60., 0., 8, 5.),
        (18., -39., 7, 7.), (67., -39., 4, 7.),
    ]),
    Court::new((159., -222.), 35., 6, WHITE, &[
        (0., 0., 7, 2.), (50., 0., 6, 2.),
        (10., -43., 6, 4.), (55., -43., 6, 4.),
    ]),
    Court::new((219., 207.), -37., 6, STONE, &[
        (0., 0., 8, 2.), (52., 0., 6, 2.),
        (-16., 44., 8, 4.), (41., 44., 7, 4.),
        (-8., 72., 5, 6.),
    ]),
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
    let wall = Mat::Building.skin(court.paint);
    let trim = Mat::Building.skin(court.paint * 0.88);
    // The distant terraces have no ground mesh. Extend the foundation
    // down to the common datum without shifting the windows or roof.
    let base = site.centre.1;
    block(
        m,
        V::UP * ((top - base) * 0.5),
        V(half, (top + base) * 0.5, DEPTH),
        wall,
    );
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
                    Mat::Railing.skin(court.paint),
                    base + V(-side * 1.22, 0., 1.1),
                    2.96,
                    1.05,
                );
            }
            if stairs {
                let glass = Mat::Building.skin(V(0.36, 0.4, 0.45) * rng.range(0.92, 1.38));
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
    for court in COURTS {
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
