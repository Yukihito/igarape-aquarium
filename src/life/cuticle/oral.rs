// A. canadensis, Daley & Bergström (2012), fig. 2, and Daley & Edgecombe
// (2014), fig. 7. Three prominent plates, unequal sectors and a small
// irregular lumen. The fit of the soft tissue, axial depth, plate counts
// between the major plates and the orientation in life are inferred.
use super::{DETAIL, HEAD, Mesh, SIDES, TAU, V, part};
use crate::scene::Material as Mat;

const CENTER: f32 = 123.; // mm from the body origin
const FRONT: usize = 8 * DETAIL;
const REAR: usize = HEAD - 2;
const MID: usize = SIDES * DETAIL / 2;
const HALF: usize = 3 * DETAIL;
const WIDTH: usize = REAR - FRONT;
const EDGE: usize = 2 * WIDTH + 4 * HALF;

pub(super) fn opening(i: usize, j: usize) -> bool {
    (FRONT..REAR).contains(&i) && (MID - HALF..MID + HALF).contains(&j)
}

// Take the actual cuticle vertices so there is no second skin across the
// mouth. Start at the anterior midline, proceeding towards positive Z.
fn border(k: usize) -> usize {
    let k = (k + HALF) % EDGE;
    let (i, j) = if k < 2 * HALF {
        (FRONT, MID + HALF - k)
    } else if k < 2 * HALF + WIDTH {
        (FRONT + k - 2 * HALF, MID - HALF)
    } else if k < 4 * HALF + WIDTH {
        (REAR, MID - HALF + (k - 2 * HALF - WIDTH))
    } else {
        (FRONT + EDGE - k, MID + HALF)
    };
    j * (HEAD + 1) + i
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Round the underside into a broad pad behind the appendage insertions.
// Ease the rear slope through the first collar fold. Leave the flanks
// and appendage sockets alone.
pub(super) fn support(p: V) -> V {
    if p.1 >= -0.010 || p.0 < 0.105 {
        return p;
    }
    let V(x, y, z) = p * 1000.;
    let dx = x - CENTER;
    let r = dx.hypot(z);
    let w = smooth((18. - r) / 7.4)
        * smooth((-y - 10.) / 6.)
        * (1. - smooth((dx - 3.) / 4.) * smooth((z.abs() - 6.) / 3.));
    let depth = 21.14 - 0.32 * (r - 9.) + 0.046 * dx - 0.008 * z * z;
    V(p.0, p.1 - w * (depth + y) * 0.001, p.2)
}

// Sector widths in degrees. The two smaller principal plates meet the
// largest at 132 degrees on either side, leaving 96 degrees posteriorly.
const PLATES: [usize; 27] = [
    38, 13, 9, 12, 8, 15, 9, 11, 8, 13, 30, 12, 8, 13, 9, 14, 10, 30, 10, 13, 8, 12, 9, 14, 11, 8,
    13,
];
const N: usize = 360;

// Radius and ventral depth in mm, plate relief and illumination inside
// the folds. Follow the outer pad into the sulcus, then turn the inner
// edges of the plates back into the recessed mouth.
const PROFILE: &[(f32, f32, f32, f32)] = &[
    (8.85, 21.09, 0., 1.),
    (8.48, 21.22, 0., 1.),
    (8.14, 21.26, 0., 0.98),
    (7.84, 21.17, 0., 0.87),
    (7.63, 20.87, 0., 0.66),
    (7.47, 20.57, 0., 0.54),
    (7.29, 20.54, 0.08, 0.57),
    (7.10, 20.76, 0.42, 0.84),
    (6.87, 20.97, 0.74, 0.99),
    (6.54, 21.13, 0.93, 1.),
    (6.12, 21.26, 1., 1.),
    (5.59, 21.36, 1., 1.),
    (5.09, 21.45, 1., 1.),
    (4.60, 21.53, 1., 1.),
    (4.08, 21.58, 1., 1.),
    (3.56, 21.61, 1., 1.),
    (3.13, 21.58, 1., 1.),
    (2.77, 21.46, 1., 0.96),
    (2.47, 21.26, 0.94, 0.91),
    (2.29, 20.95, 0.8, 0.83),
    (2.17, 20.53, 0.61, 0.67),
    (2.06, 20.07, 0.35, 0.49),
    (1.92, 19.39, 0.14, 0.32),
    (1.73, 18.53, 0., 0.21),
    (1.40, 17.68, 0., 0.14),
    (0.88, 17.11, 0., 0.088),
    (0.36, 16.82, 0., 0.06),
];

fn meridian(k: usize, ring: usize) -> (V, f32, f32) {
    let a = k as f32 * TAU / N as f32;
    let (r, d, relief, light) = PROFILE[ring];
    // Uneven curvature along the folds between the plates.
    let bend =
        (0.056 * (a * 5. + 0.4).sin() + 0.032 * (a * 8. - 0.55).cos()) * smooth((7.8 - r) / 4.4);
    let (s, c) = (a + bend).sin_cos();
    let mut col = (k + PLATES[0] / 2) % N;
    let mut plate = 0;
    while col >= PLATES[plate] {
        col -= PLATES[plate];
        plate += 1;
    }
    let width = PLATES[plate];
    let u = col as f32 / width as f32;
    let inner = smooth((6.5 - r) / 4.);
    let major = width >= 30;
    let wave = (plate as f32 * 4.17).sin();
    let ridge = (u * TAU * 0.5).sin();
    let groove = (1. - smooth(col.min(width - col) as f32 / 2.4)) * relief;
    // Several plates split into lobes towards their outer margins.
    let fork = if width >= 11 {
        smooth((r - 4.4) / 2.) * (1. - smooth((u - 0.48 - 0.09 * wave).abs() * 5.)) * relief
    } else {
        0.
    };
    let crown = if major { 0.51 } else { 0.23 + 0.07 * wave };
    let nodes = if major {
        let mound = |x: f32, y: f32| (-((u - x) * 9.).powi(2) - ((r - y) * 2.9).powi(2)).exp();
        mound(0.35, 5.32 + 0.36 * wave) + mound(0.62, 4.95) + mound(0.53, 4.2 + 0.1 * wave)
    } else {
        0.
    };
    let height = crown * ridge * relief + 0.18 * nodes;
    // Four rounded projections on the inner margin of the largest plate
    // (ROM 61669). Lower, uneven nodes on the other two.
    let teeth = if major {
        let count = if plate == 0 { 4. } else { 3. };
        (u * TAU * 0.5 * count).sin().powi(2) * smooth((3.7 - r) / 0.8) * relief
    } else {
        0.
    };
    let lobe = (3. * a + 0.22).cos();
    let broad = 0.12 * (a * 5. + 0.6).sin() + 0.18 * lobe + 0.06 * (a * 9.).sin();
    let reach = if major { 0.66 } else { 0.18 + 0.11 * wave };
    let radius = r * (1. + 0.026 * c * c) + broad * smooth(r / 4.)
        - inner * (0.27 * lobe + reach * ridge + 0.21 * teeth) * smooth(r / 2.);
    let depth = d
        + (0.048 * r * c - 0.007 * (r * s).powi(2) + broad) * smooth(r / 5.)
        + height
        + 0.22 * teeth
        - 0.18 * groove
        - 0.13 * fork;
    let tone =
        light * (1. - 0.27 * groove - 0.26 * fork + 0.12 * nodes + 0.09 * ridge * wave * relief);
    (
        V(CENTER + radius * c, -depth, radius * s) * 0.001,
        tone,
        relief,
    )
}

pub(super) fn cone(mesh: &mut Mesh, base: usize, id: usize, tint: V) {
    let skin = part(id, Mat::Mouth, tint);
    // Duplicate the rim with the mouth material and its own UV convention.
    let seam = mesh.vertices.len() as u32;
    for k in 0..EDGE {
        let mut v = mesh.vertices[base + border(k)];
        v.material = skin.mat as f32;
        v.uv = [0., 1.];
        mesh.vertices.push(v);
    }
    let start = mesh.vertices.len() as u32;
    let first_index = mesh.indices.len();
    // Stitch the coarser opening to the fine rim in angular order.
    let edge = |k: usize| seam + (k % EDGE) as u32;
    let angle = |k: usize| {
        let p = mesh.vertices[edge(k) as usize].p;
        let a = p.2.atan2(p.0 - CENTER * 0.001);
        if k == 0 {
            0.
        } else if k == EDGE {
            N as f32
        } else {
            a.rem_euclid(TAU) * N as f32 / TAU
        }
    };
    let mut col = 0;
    for k in 0..EDGE {
        let mid = ((angle(k) + angle(k + 1)) * 0.5).round() as usize;
        while col < mid {
            let b = start + col as u32;
            mesh.indices.extend_from_slice(&[edge(k), b + 1, b]);
            col += 1;
        }
        mesh.indices
            .extend_from_slice(&[edge(k), edge(k + 1), start + col as u32]);
    }
    while col < N {
        let b = start + col as u32;
        mesh.indices.extend_from_slice(&[edge(0), b + 1, b]);
        col += 1;
    }

    mesh.grid(N, PROFILE.len() - 1, |k, i| {
        let (p, tone, relief) = meridian(k % N, i);
        let color = tint.lerp(V(0.49, 0.385, 0.265), relief);
        let mut v = skin.v(p, V::default(), relief, tone, 0.);
        v.tint = color * tone;
        v
    });
    let end = mesh.vertices.len() as u32;
    mesh.vertices.push(part(id, Mat::Mouth, tint * 0.048).v(
        V(CENTER * 0.001, -0.01676, 0.),
        -V::UP,
        0.,
        0.048,
        0.,
    ));
    for i in end - 1 - N as u32..end - 1 {
        mesh.indices.extend_from_slice(&[i, i + 1, end]);
    }

    // The sides of a furrow can differ greatly in area. Give both
    // faces equal weight so the normal follows the narrow inner ridges.
    for tri in mesh.indices[first_index..].chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize].p);
        let face = (b - a).cross(c - a);
        let n = face / face.len().max(1e-14);
        for &i in tri {
            if (start..end).contains(&i) {
                let v = &mut mesh.vertices[i as usize];
                v.n = v.n + n;
            }
        }
    }
    for row in mesh.vertices[start as usize..end as usize].chunks_exact_mut(N + 1) {
        row[0].n = row[0].n + row[N].n;
        row[N].n = row[0].n;
        for v in row {
            v.n = v.n.unit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ventral_skin_meets_the_cone_and_leaves_a_recessed_lumen() {
        assert_eq!(PLATES.iter().sum::<usize>(), N);
        assert_eq!(PLATES.iter().filter(|&&w| w >= 30).count(), 3);
        let mut mesh = Mesh::default();
        super::super::body(&mut mesh, 0, V::UP);
        let first = mesh
            .vertices
            .iter()
            .position(|v| v.material == Mat::Mouth.raw())
            .unwrap();
        let mouth = &mesh.vertices[first..];
        let mut rim = [0; EDGE];
        let mut seat = [0; EDGE];
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
            if a.material == Mat::Mouth.raw() {
                // One continuous, inward-tapering surface, even under the
                // projecting nodes. It cannot double back across itself.
                assert!((b.p - a.p).cross(c.p - a.p).1 < 0., "fold at {tri:?}");
            }
            for j in 0..3 {
                let a = tri[j] as usize;
                let b = tri[(j + 1) % 3] as usize;
                if (first..first + EDGE).contains(&a) && b == first + (a - first + 1) % EDGE {
                    rim[a - first] += 1;
                }
                if b < (HEAD + 1) * (SIDES * DETAIL + 1) {
                    let i = b % (HEAD + 1);
                    let row = b / (HEAD + 1);
                    assert!(!(FRONT < i && i < REAR && row.abs_diff(MID) < HALF));
                    if i == FRONT || i == REAR || row.abs_diff(MID) == HALF {
                        if let Some(k) = (0..EDGE).find(|&k| border(k) == b && border(k + 1) == a) {
                            seat[k] += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(rim, [1; EDGE]);
        assert_eq!(seat, [1; EDGE]);
        for k in 0..EDGE {
            let edge = mesh.vertices[border(k)];
            assert_eq!(mouth[k].p, edge.p);
            assert_eq!(mouth[k].n, edge.n);
        }
        let deepest = mouth.iter().map(|v| v.p.1).fold(0., f32::min);
        assert!((-0.024..-0.021).contains(&deepest));
        assert!(mouth.last().unwrap().p.1 - deepest > 0.004);
        for ring in mouth[EDGE..].chunks_exact(N + 1) {
            assert!(ring[0] == ring[N]);
        }
    }
}
