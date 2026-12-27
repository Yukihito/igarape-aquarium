// Daley & Edgecombe (2014), figs. 5 and 17. The thirteen trunk units
// carry paired blades dorsally. Their relief is an artistic inference:
// keep the cuticle continuous, with folds rather than separate hard plates.
use super::{Mesh, SEGMENTS, TAU, V, body_shape, part, spine};

// Distance from the anterior fold in units of one segment, radial relief.
// Broad crown, narrow posterior lip and a short, recessed flexible join.
const PROFILE: [(f32, f32); 10] = [
    (0., -0.087),
    (0.043, -0.040),
    (0.14, -0.014),
    (0.35, -0.005),
    (0.62, 0.006),
    (0.79, 0.012),
    (0.87, 0.035),
    (0.914, 0.038),
    (0.946, 0.013),
    (0.977, -0.063),
];
const HEAD: usize = 16;
const LAST: usize = HEAD + SEGMENTS * PROFILE.len();
const SIDES: usize = 48;

fn ring(i: usize, angle: f32) -> (V, f32) {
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
        return (V(x, 0., 0.), u);
    }
    let w = body_shape(x);
    let dorsal = (0.73 + c).clamp(0., 1.);
    let shoulder = (1. - (s.abs() - 0.53).powi(2) * 6.).max(0.).powi(2);
    let trunk = (u + 0.45).clamp(0., 1.) * (SEGMENTS as f32 + 0.5 - u).clamp(0., 1.);
    // Sweep the lateral ends back towards each flap. The two shoulders
    // stand slightly proud of the midline and fade into the ventral skin.
    let sweep = w * trunk * (0.0044 * shoulder - 0.0095 * s * s - 0.0024 * c.powi(12)) * dorsal;
    let relief = relief * (0.18 + dorsal * (0.25 + 0.50 * shoulder + 0.49 * s * s));
    let y = 0.024 * c * w * (1. + relief + 0.095 * shoulder * dorsal * trunk);
    let z = 0.036 * s * w * (1. + 0.69 * relief);
    // The lower margin of each flank curls over the soft insertion.
    // Tuck it in again just above the muscle, leaving a narrow recess.
    let rim = (1. - ((c + 0.22) / 0.24).powi(2)).max(0.).powi(2);
    let rim = rim * w * trunk * (0.56 + 0.44 * (u.fract() * TAU * 0.5).sin());
    (V(x + sweep, y - 0.0015 * rim, z + 0.0042 * s * rim), u)
}

pub(super) const INSERTION_COLS: usize = PROFILE.len();

// Reuse the exact two rows of the body grid at the flank and belly.
// Each attachment follows the folds, including their posterior sweep.
pub(super) fn insertion(segment: usize, side: f32, col: usize, upper: bool) -> V {
    let row = if upper { 15 } else { 19 };
    let row = if side > 0. { row } else { SIDES - row };
    ring(
        HEAD + segment * INSERTION_COLS + col,
        TAU * row as f32 / SIDES as f32,
    )
    .0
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

pub(super) fn body(mesh: &mut Mesh, id: usize, tint: V) {
    let skin = part(id, 30, tint);
    mesh.grid(LAST, SIDES, |i, j| {
        let a = TAU * (j % SIDES) as f32 / SIDES as f32;
        let (p, u) = ring(i, a);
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
        skin.v(p, n, u, a.sin(), 0.)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_skin_closes_at_the_seam_and_nose() {
        let mut mesh = Mesh::default();
        body(&mut mesh, 0, V::default());
        let stride = LAST + 1;
        for row in mesh.vertices.chunks_exact(stride) {
            assert_eq!(row[0].p, mesh.vertices[0].p);
            for (i, v) in row.iter().enumerate() {
                assert!((v.n.len() - 1.).abs() < 1e-5);
                assert!(v.p.1.abs() < 0.026);
                if i > 0 {
                    assert!(v.p.0 < row[i - 1].p.0, "fold reversed at ring {i}");
                }
            }
        }
        for (a, b) in mesh.vertices[..stride]
            .iter()
            .zip(&mesh.vertices[SIDES * stride..])
        {
            assert_eq!(a.p, b.p);
            assert_eq!(a.n, b.n);
        }
    }

    #[test]
    fn each_flap_has_its_own_crown_and_recessed_rear_fold() {
        for j in 0..SEGMENTS {
            let front = HEAD + j * PROFILE.len();
            let rear = front + PROFILE.len();
            for angle in [0., 0.55, 1.1] {
                let (a, u) = ring(front, angle);
                let (b, v) = ring(rear, angle);
                assert_eq!((u, v), (j as f32, (j + 1) as f32));
                assert!(a.0 > spine::station(j) && b.0 < spine::station(j));
                let lip = ring(rear - 3, angle).0;
                assert!(lip.1 > b.1);
            }
        }
    }
}
