// Daley & Edgecombe (2014), figs. 5 and 17. The thirteen trunk units
// carry paired blades dorsally. Their relief is an artistic inference:
// keep the cuticle continuous, with folds rather than separate hard plates.
use super::{Mesh, SEGMENTS, TAU, V, part, spine};
use crate::scene::Material as Mat;

mod oral;

// Distance from the anterior fold in units of one segment, radial relief.
// Round both sides of the crease. The high point lies over the
// swimming muscles, well forward of the posterior fold.
const PROFILE: [(f32, f32); 10] = [
    (0., -0.043),
    (0.054, -0.027),
    (0.13, -0.009),
    (0.25, 0.004),
    (0.44, 0.015),
    (0.62, 0.020),
    (0.74, 0.016),
    (0.835, 0.007),
    (0.913, -0.012),
    (0.966, -0.036),
];
// Refine only the head. The original 16 stations still locate H1–H3.
const DETAIL: usize = 3;
const HEAD: usize = 16 * DETAIL;
const LAST: usize = HEAD + SEGMENTS * PROFILE.len();
const SIDES: usize = 48;

// Half breadth, height above the axis and depth below it, in mm.
// The axial core stays broad behind the head (fig. 17). Paired muscle
// traces spread apart as far as L5, then converge (figs. 7, 9). Use
// that landmark for the shoulders, not as a measurement of body width.
// The depth of the belly and the transition into the fan are inferred.
const SECTIONS: &[(f32, V)] = &[
    (124., V(28., 19., 20.)),  // between the eyes
    (110., V(24., 15.5, 17.)), // behind the head
    (81., V(29., 19.8, 20.)),
    (40., V(31.6, 22., 21.)),
    (18., V(32., 21.8, 20.5)), // L5
    (-36., V(30.8, 18.6, 19.5)),
    (-66., V(27.8, 16.8, 18.)),
    (-94., V(21., 14.2, 13.8)),
    (-125., V(12.4, 9., 8.)),
    (-147., V(9.8, 6.8, 6.3)),
    (-158., V(9., 6., 6.)),
];

// Monotone Hermite tangents keep the narrow collar and the low tail
// from overshooting between sections.
fn slope(i: usize) -> V {
    if i == 0 || i + 1 == SECTIONS.len() {
        return V::default();
    }
    let (x, a) = SECTIONS[i - 1];
    let (y, b) = SECTIONS[i];
    let (z, c) = SECTIONS[i + 1];
    let l = (b - a) / (x - y);
    let r = (c - b) / (y - z);
    let limit = |p: f32, q: f32| if p * q > 0. { 2. * p * q / (p + q) } else { 0. };
    V(limit(l.0, r.0), limit(l.1, r.1), limit(l.2, r.2))
}

pub(super) fn section(x: f32) -> V {
    let x = x * 1000.;
    let (brow, radii) = SECTIONS[0];
    if x >= brow {
        let t = (x - brow) / (143. - brow);
        return radii * (0.001 * (1. - t * t).max(0.).sqrt());
    }
    let i = SECTIONS
        .partition_point(|&(at, _)| at > x)
        .min(SECTIONS.len() - 1);
    let (front, a) = SECTIONS[i - 1];
    let (rear, b) = SECTIONS[i];
    let span = front - rear;
    let t = ((front - x) / span).min(1.);
    let bend = slope(i - 1) * (1. - t) - slope(i) * t;
    (a.lerp(b, t * t * (3. - 2. * t)) + bend * (span * t * (1. - t))) * 0.001
}

fn surface(i: usize, angle: f32) -> (V, f32, f32) {
    let (s, c) = angle.sin_cos();
    let step = spine::station(0) - spine::station(1);
    let front = spine::station(0) + 0.5 * step;
    let (x, relief, u) = if i < HEAD {
        // Round the head down into the first fold, preserving the eye sockets.
        let t = ((HEAD - i) as f32 / HEAD as f32 * TAU * 0.25).sin();
        let x = front + (0.143 - front) * t;
        (x, 0.016 * (1. - t), (front - x) / step)
    } else {
        let (t, h) = PROFILE[(i - HEAD) % PROFILE.len()];
        let u = ((i - HEAD) / PROFILE.len()) as f32 + t;
        (front - step * u, h, u)
    };
    if i == 0 {
        let (p, value) = super::carapace::seat(V(x, 0., 0.));
        return (p, u, value);
    }
    let V(radius, back, belly) = section(x);
    let w = radius / 0.036;
    let dorsal = (0.73 + c).clamp(0., 1.);
    let shoulder = (1. - (s.abs() - 0.53).powi(2) * 6.).max(0.).powi(2);
    let trunk = (u + 0.45).clamp(0., 1.) * (SEGMENTS as f32 + 0.5 - u).clamp(0., 1.);
    // Sweep the lateral ends back towards each flap. The two shoulders
    // stand slightly proud of the midline and fade into the ventral skin.
    let sweep = w * trunk * (0.0044 * shoulder - 0.0095 * s * s - 0.0024 * c.powi(12)) * dorsal;
    // Shallow along the axial strip, fuller over the paired muscles.
    // Taper the relief at the ends of the swimming series.
    let muscle = (1. - ((u - 4.8) / 9.).powi(2)).max(0.);
    let relief =
        relief * (0.17 + dorsal * (0.13 + 0.47 * shoulder + 0.46 * s * s)) * (0.76 + 0.24 * muscle);

    let height = if c > 0. { back } else { belly };
    let y = height * c * (1. + relief + 0.095 * shoulder * dorsal * trunk);
    let z = radius * s * (1. + 0.69 * relief);
    // The lower margin of each flank curls over the soft insertion.
    // Tuck it in again just above the muscle, leaving a narrow recess.
    let rim = (1. - ((c + 0.22) / 0.24).powi(2)).max(0.).powi(2);
    let rim = rim * w * trunk * (0.56 + 0.44 * (u.fract() * TAU * 0.5).sin());
    let p = V(x + sweep, y - 0.0015 * rim, z + 0.0042 * s * rim);
    if i < HEAD {
        let (p, value) = super::carapace::seat(p);
        (oral::support(p), u, value)
    } else {
        (oral::support(p), u, 1.)
    }
}

fn ring(i: usize, angle: f32) -> (V, f32) {
    let (p, u, _) = surface(i, angle);
    (p, u)
}

pub(super) const INSERTION_COLS: usize = PROFILE.len();

// Each small anterior flap spans two original intervals of
// the head grid. H3 ends exactly where the first trunk muscle starts.
pub(super) fn collar(i: usize, side: f32) -> V {
    flank(HEAD - (6 - i) * DETAIL, side, true)
}

// Reuse the exact two rows of the body grid at the flank and belly.
// Each attachment follows the folds, including their posterior sweep.
pub(super) fn insertion(segment: usize, side: f32, col: usize, upper: bool) -> V {
    flank(HEAD + segment * INSERTION_COLS + col, side, upper)
}

fn flank(i: usize, side: f32, upper: bool) -> V {
    let row = if upper { 15 } else { 19 };
    let row = if side > 0. { row } else { SIDES - row };
    ring(i, TAU * row as f32 / SIDES as f32).0
}

// The last ring opens directly into the caudal base. Walk its dorsal
// and ventral halves in the same order, from left to right.
pub(super) fn posterior(col: usize, upper: bool) -> V {
    let row = if upper {
        (col + SIDES * 3 / 4) % SIDES
    } else {
        SIDES * 3 / 4 - col
    };
    ring(LAST, TAU * row as f32 / SIDES as f32).0
}

// Two ventrolateral openings below the cheek plates. Walk the perimeter
// in the same order as the shaft rings, reversing on the opposite side.
const SOCKET_X: usize = 14;
const SOCKET_Y: usize = 44;
const WIDTH: usize = 14;
const HEIGHT: usize = 18;
pub(super) const RIM: usize = 2 * (WIDTH + HEIGHT);
fn outside_socket(i: usize, j: usize) -> bool {
    let j = j.min(SIDES * DETAIL - 1 - j);
    !(SOCKET_X..SOCKET_X + WIDTH).contains(&i) || !(SOCKET_Y..SOCKET_Y + HEIGHT).contains(&j)
}

// Pull the corners of the grid opening onto an ellipse, fading back
// to the unmodified head before the first small flap.
fn socket_coords(i: usize, j: usize) -> (f32, f32) {
    let x = i as f32;
    let y = j.min(SIDES * DETAIL - j) as f32;
    let u = (x - SOCKET_X as f32) * 2. / WIDTH as f32 - 1.;
    let v = (y - SOCKET_Y as f32) * 2. / HEIGHT as f32 - 1.;
    let r = u.abs().max(v.abs());
    let flap = HEAD - 6 * DETAIL;
    if r > 1.55 || r < 0.001 || i >= flap {
        return (x, j as f32);
    }
    let t = ((1.55 - r) / 0.55).clamp(0., 1.);
    let w = (1. - r / u.hypot(v)) * t * t * (3. - 2. * t);
    let y = y - 0.5 * HEIGHT as f32 * v * w;
    let x = x - 0.5 * WIDTH as f32 * u * w;
    (
        x,
        if j > SIDES * DETAIL / 2 {
            (SIDES * DETAIL) as f32 - y
        } else {
            y
        },
    )
}

pub(super) fn socket(mesh: &Mesh, base: usize, side: f32) -> [crate::abi::Vertex; RIM] {
    std::array::from_fn(|col| {
        let k = (if side > 0. { col } else { RIM - col } + HEIGHT / 2) % RIM;
        let (i, j) = if k < HEIGHT {
            (WIDTH, k)
        } else if k < HEIGHT + WIDTH {
            (WIDTH + HEIGHT - k, HEIGHT)
        } else if k < 2 * HEIGHT + WIDTH {
            (0, 2 * HEIGHT + WIDTH - k)
        } else {
            (k - 2 * HEIGHT - WIDTH, 0)
        };
        let row = if side > 0. {
            SOCKET_Y + j
        } else {
            SIDES * DETAIL - SOCKET_Y - j
        };
        mesh.vertices[base + row * (HEAD + 1) + SOCKET_X + i]
    })
}

pub(super) fn body(mesh: &mut Mesh, id: usize, tint: V) {
    let base = mesh.vertices.len();
    let skin = part(id, Mat::Cuticle, tint);
    let vertex = |i: usize, a: f32| {
        let (p, u, value) = surface(i, a);
        let n = match i {
            0 => V(1., 0., 0.),
            _ => {
                // Equal weight for either face even at closely sampled lips.
                let mut along = (p - ring(i - 1, a).0).unit();
                if i < LAST {
                    along = along + (ring(i + 1, a).0 - p).unit();
                }
                let across = ring(i, a + 0.01).0 - ring(i, a - 0.01).0;
                along.cross(across.unit()).unit()
            }
        };
        let mut v = skin.v(p, n, u, a.sin(), 0.);
        v.tint = v.tint * value;
        v
    };
    let angle = |j: usize| TAU * (j % SIDES) as f32 / SIDES as f32;
    mesh.grid_where(
        HEAD,
        SIDES * DETAIL,
        |i, j| {
            // Collapse the extra edges onto the exact trunk seam vertices.
            let a = if i == HEAD {
                angle((j + DETAIL / 2) / DETAIL)
            } else {
                angle(j / DETAIL) + TAU * (j % DETAIL) as f32 / (SIDES * DETAIL) as f32
            };
            let (x, y) = socket_coords(i, j);
            if x == i as f32 && y == j as f32 {
                return vertex(i, a);
            }
            let a = TAU * y / (SIDES * DETAIL) as f32;
            let mut left = vertex(x.floor() as usize, a);
            let right = vertex(x.ceil() as usize, a);
            let t = x.fract();
            left.p = left.p.lerp(right.p, t);
            left.n = left.n.lerp(right.n, t).unit();
            left.tint = left.tint.lerp(right.tint, t);
            left.uv[0] += t * (right.uv[0] - left.uv[0]);
            left
        },
        |i, j| outside_socket(i, j) && !oral::opening(i, j),
    );
    mesh.grid(LAST - HEAD, SIDES, |i, j| vertex(i + HEAD, angle(j)));
    oral::cone(mesh, base, id, tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadth_and_depth_change_independently_from_head_to_tail() {
        let head = section(0.124);
        let collar = section(0.110);
        let shoulder = section(spine::station(4));
        let mid = section(spine::station(7));
        let waist = section(spine::station(11));
        assert!(collar.0 < head.0 && head.0 < shoulder.0);
        assert!(mid.0 > 0.9 * shoulder.0 && mid.1 < 0.9 * shoulder.1);
        assert!(waist.0 < 0.5 * mid.0);
        // The taper eases as it reaches the base of the tail fan.
        assert!(mid.0 - waist.0 > 4. * (waist.0 - section(spine::station(12)).0));
    }

    #[test]
    fn folded_skin_closes_at_the_seam_and_nose() {
        let mut mesh = Mesh::default();
        body(&mut mesh, 0, V::default());
        let (head, rest) = mesh.vertices.split_at((HEAD + 1) * (SIDES * DETAIL + 1));
        let trunk = &rest[..(LAST - HEAD + 1) * (SIDES + 1)];
        for (patch, stride, nose) in [(head, HEAD + 1, true), (trunk, LAST - HEAD + 1, false)] {
            assert!(patch[..stride] == patch[patch.len() - stride..]);
            for row in patch.chunks_exact(stride) {
                if nose {
                    assert_eq!(row[0].p, head[0].p);
                }
                for (i, v) in row.iter().enumerate() {
                    assert!((v.n.len() - 1.).abs() < 1e-5);
                    assert!(v.p.1.abs() < 0.026);
                    if i > 0 && !nose {
                        assert!(v.p.0 < row[i - 1].p.0, "fold reversed at ring {i}");
                    }
                }
            }
        }
        for (j, row) in head.chunks_exact(HEAD + 1).enumerate() {
            assert!(row[HEAD] == trunk[(j + DETAIL / 2) / DETAIL * (LAST - HEAD + 1)]);
        }
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| mesh.vertices[tri[k] as usize]);
            if a.p != b.p && b.p != c.p && a.p != c.p {
                assert!(
                    (b.p - a.p).cross(c.p - a.p).dot(a.n + b.n + c.n) > 0.,
                    "inverted triangle {tri:?} at {:?}",
                    a.p
                );
            }
        }
    }

    #[test]
    fn broad_muscle_crowns_fall_away_into_both_folds() {
        for j in 0..SEGMENTS {
            let front = HEAD + j * PROFILE.len();
            let rear = front + PROFILE.len();
            for angle in [0., 0.55, 1.1] {
                let (a, u) = ring(front, angle);
                let (b, v) = ring(rear, angle);
                assert_eq!((u, v), (j as f32, (j + 1) as f32));
                assert!(a.0 > spine::station(j) && b.0 < spine::station(j));
                // Remove the axial taper before comparing heights.
                // In particular the first segment rises away from the neck.
                let step = spine::station(0) - spine::station(1);
                let height = |i| {
                    let (p, u) = ring(i, angle);
                    let x = spine::station(0) + step * (0.5 - u);
                    p.1 / (section(x).1 * angle.cos())
                };
                let crown = height(front + 5);
                for crease in [front, rear] {
                    let depth = crown - height(crease);
                    // The shoulders also taper into the neck and tail.
                    let limit = if crease == HEAD || crease == LAST {
                        0.12
                    } else {
                        0.065
                    };
                    assert!((0.008..limit).contains(&depth), "joint {j}, relief {depth}");
                }
                assert!(height(rear - 2) < crown);
            }
        }
    }
}
