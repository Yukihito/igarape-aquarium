// Daley & Edgecombe (2014), fig. 16. Three pairs flank a shorter,
// symmetric median blade. Relief and flex of the shared base are inferred.
use super::{Mesh, PI, V, cuticle, part, spine};
use crate::scene::Material as Mat;

const COLS: usize = 12;
const ROOT_ROWS: usize = 8;
const TINT: V = V(0.67, 0.62, 0.5);

// Partition the 24 edges on each half of the terminal ring. Keep
// identical vertices on its seam even after the lens refracts the mesh.
const BOUNDS: [usize; 8] = [0, 3, 7, 10, 14, 17, 21, 24];

fn insertion(j: usize, col: usize, upper: bool, seam: bool) -> V {
    let lo = BOUNDS[j];
    let span = BOUNDS[j + 1] - lo;
    let k = col * span;
    if seam {
        return cuticle::posterior(lo + (k + COLS / 2) / COLS, upper);
    }
    let i = lo + k / COLS;
    let a = cuticle::posterior(i, upper);
    if k % COLS == 0 {
        a
    } else {
        a.lerp(
            cuticle::posterior(i + 1, upper),
            (k % COLS) as f32 / COLS as f32,
        )
    }
}

// The fan flares from a narrow waist. The scalloped trailing edge of
// this pad is also the first row of each free membrane.
fn edge(j: usize, u: f32) -> V {
    let lateral = (j as f32 + u - 3.5) / 3.5;
    let bow = lateral * lateral;
    V(
        -0.175 + 0.006 * bow - 0.00065 * (4. * u * (1. - u)),
        0.0007 + 0.0027 * bow,
        0.017 * lateral,
    )
}

fn normal(j: usize, u: f32) -> V {
    V(0.19, 1., -0.25 * (j as f32 + u - 3.5) / 3.5).unit()
}

pub(super) fn base(m: &mut Mesh, id: usize) {
    let tissue = part(id, Mat::TailRoot, TINT);
    for upper in [true, false] {
        let sign = if upper { 1. } else { -1. };
        for j in 0..7 {
            m.grid(COLS, ROOT_ROWS, |col, row| {
                let u = col as f32 / COLS as f32;
                let t = row as f32 / ROOT_ROWS as f32;
                let q = (j as f32 + u - 3.5) / 3.5;
                let a = insertion(j, col, upper, row == 0);
                let b = edge(j, u);
                // A shallow tendon rises over each blade. Both surfaces
                // meet at the sides of the pad and at each blade's base.
                let height = (0.0008 * (1. - q * q) + 0.0012 * 4. * u * (1. - u)) * sign;
                let mut p = a.lerp(b, t) + V::UP * (4. * t * (1. - t) * height);
                p.2 -= 0.0016 * q * (PI * t).sin().max(0.);
                let n = V(-0.18, sign * (1. - q * q), q)
                    .unit()
                    .lerp(normal(j, u) * sign, t)
                    .unit();
                let ridge = 4. * t * (1. - t) * (u - 0.5);
                let n = (n + V(0., 0., ridge * 0.64)).unit();
                tissue.v(p, n, u, t * 0.25, 0.04 * t * t)
            });
        }
    }
}

fn vane(j: usize, u: f32, t: f32) -> V {
    let index = j as i32 - 3;
    let side = index.signum() as f32;
    let (x, y, z, width) = match index.abs() {
        0 => (-0.207, 0.006, 0., 0.011),
        1 => (-0.219, 0.009, 0.012, 0.016),
        2 => (-0.216, 0.012, 0.028, 0.019),
        _ => (-0.206, 0.015, 0.049, 0.021),
    };
    let start = edge(j, 0.5);
    let tip = V(x, y, z * side);
    let d = tip - start;
    let across = V(d.2, 0., -d.0).unit();
    let arc = (PI * t).sin().max(0.);
    // Bow the anterior margin outward and leave a straighter trailing
    // margin. A round tip closes the two edges without a clipped end.
    let spread = (0.5 * PI * t).sin() * (1. - t.powi(3)).sqrt() * (1.25 - 0.35 * t);
    let bow = width * (spread * (u - 0.5) + side * 0.26 * arc);
    edge(j, u).lerp(tip, t) + across * bow + V::UP * (arc * (0.0014 * 4. * u * (1. - u) - 0.0007))
}

pub(super) fn blades(m: &mut Mesh, id: usize) {
    let film = part(id, Mat::TailBlade, TINT);
    // Seen through the water from above, outer blades overlap the lower
    // inner pair. Cluster samples near the rounded ends.
    for j in [3, 2, 4, 1, 5, 0, 6] {
        m.patch(COLS, 20, |u, s| {
            let t = 1. - (1. - s).powi(2);
            let p = vane(j, u, t);
            let n = (normal(j, u) + V(0., 0., (u - 0.5) * 0.46 * (PI * t).sin())).unit();
            let mut vertex = film.v(p, n, u, 0.25 + 0.75 * t, 0.04 + 0.20 * t);
            vertex.jaw_gill = spine::bind(id, p.0);
            vertex
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::geometry;

    #[test]
    fn all_seven_blades_join_the_last_ring_through_one_closed_base() {
        let mut mesh = Mesh::default();
        let opaque = geometry(&mut mesh);
        let start = mesh.indices[opaque] as usize;
        let shell = &mesh.vertices[..start];
        let root: Vec<_> = shell
            .iter()
            .filter(|v| v.animal == 0. && v.material == Mat::TailRoot.raw())
            .collect();
        let membrane: Vec<_> = mesh.vertices[start..]
            .iter()
            .filter(|v| v.animal == 0. && v.material == Mat::TailBlade.raw())
            .collect();

        for upper in [true, false] {
            for i in 0..=24 {
                let p = cuticle::posterior(i, upper);
                assert!(
                    shell
                        .iter()
                        .any(|v| v.material == Mat::Cuticle.raw() && v.p == p)
                );
                assert!(
                    root.iter()
                        .any(|v| v.p == p && v.motion == 0. && v.jaw_gill == spine::bind(0, p.0))
                );
            }
        }
        let join: Vec<_> = membrane.iter().filter(|v| v.uv[1] == 0.25).collect();
        assert_eq!(join.len(), 7 * (COLS + 1));
        for blade in join {
            // The dorsal and ventral surfaces must both meet the film
            // with identical joint weights and lift on every stroke.
            assert_eq!(
                root.iter()
                    .filter(|r| r.p == blade.p
                        && r.uv == blade.uv
                        && r.motion == blade.motion
                        && r.jaw_gill == blade.jaw_gill)
                    .count(),
                2
            );
        }
        assert!(membrane.iter().all(|v| v.p.0 < -0.165 && v.n.len() > 0.99));
    }

    #[test]
    fn fan_is_bilateral_with_shortest_blade_at_the_centre() {
        let mut length = 0.;
        for j in 3..7 {
            let current = (vane(j, 0.5, 1.) - edge(j, 0.5)).len();
            assert!(current > length);
            length = current;
            for i in 0..=COLS {
                let u = i as f32 / COLS as f32;
                for t in [0., 0.25, 0.5, 0.75, 1.] {
                    let p = vane(j, u, t);
                    let other = vane(6 - j, 1. - u, t);
                    assert!((p - V(other.0, other.1, -other.2)).len() < 1e-6);
                }
            }
        }
    }
}
