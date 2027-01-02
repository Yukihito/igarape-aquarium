//! The manufactured profile survives right up to a spall. Dimensions in metres.
use super::{EDGE, Mesh, Skin, V};
use std::f32::consts::FRAC_PI_2;

// (distance from the road edge, height below the crown), outward normal.
// Keep the existing footing and joints. A wider radius faces traffic.
fn crown() -> Vec<(V, V)> {
    let mut points = Vec::new();
    for (center, radius, sign, count) in [(0.029, 0.030, -1., 6), (0.200, 0.015, 1., 4)] {
        if sign > 0. {
            for x in [0.062, 0.093, 0.131, 0.168] {
                points.push((V(x, 0., 0.), V::UP));
            }
        }
        for i in 0..=count {
            let t = if sign < 0. { count - i } else { i };
            let (x, y) = (FRAC_PI_2 * t as f32 / count as f32).sin_cos();
            let n = V(sign * x, y, 0.);
            points.push((V(center, -radius, 0.) + n * radius, n));
        }
    }
    points
}

pub(super) fn block(m: &mut Mesh, skin: Skin, s: f32, z: f32, top: f32) {
    let mut profile = crown();
    let last = profile.len() - 1;
    let vertex = |p: V, n: V, dz: f32| {
        let p = V(s * (EDGE + p.0), top + p.1, z + dz);
        skin.v(p, V(s * n.0, n.1, n.2), p.1, p.2, 0.)
    };
    // Rectangular patches can share one continuous indirect-light chart
    // across the tangent points. Ends have hard normals and their own charts.
    for sign in [-1., 1.] {
        m.grid(last, 1, |i, j| {
            let mut p = profile[i].0;
            if j == 1 {
                p.1 = -0.29;
            }
            vertex(p, V(0., 0., sign), sign * 0.499)
        });
    }
    profile.insert(0, (V(-0.001, -0.29, 0.), V(-1., 0., 0.)));
    profile.push((V(0.215, -0.29, 0.), V(1., 0., 0.)));
    m.grid(profile.len() - 1, 1, |i, j| {
        let (p, n) = profile[i];
        vertex(p, n, if j == 0 { -0.499 } else { 0.499 })
    });
}

// Each fractured triangle has its own bank lightmap chart. UV.y is the
// longitudinal joint coordinate on cast faces, 0 on loose skins and 100 on raw concrete.
pub(super) fn triangle(
    m: &mut Mesh,
    skin: Skin,
    points: [V; 3],
    normals: Option<[V; 3]>,
    joint: bool,
) {
    let [a, b, c] = points;
    let n = (b - a).cross(c - a).unit();
    let start = m.vertices.len() as u32;
    for (i, p) in points.into_iter().enumerate() {
        let uv = if normals.is_none() {
            100.
        } else if joint {
            p.2
        } else {
            0.
        };
        m.vertices.push(skin.v(
            p + V(EDGE, 0., 0.),
            normals.map_or(n, |ns| ns[i]),
            p.1,
            uv,
            0.,
        ));
    }
    m.indices.extend([start, start + 1, start + 2]);
}

// Section perpendicular to Z. The middle block slid towards the road
// and tipped into the water, exposing two independent fracture surfaces.
pub(super) fn broken(m: &mut Mesh, skin: Skin, piece: usize) {
    let mut section = crown();
    for (x, n) in [(-0.001, -1.), (0.215, 1.)] {
        for y in [-0.071, -0.132, -0.19] {
            let v = (V(x, y, 0.), V(n, 0., 0.));
            if n < 0. {
                section.insert(0, v)
            } else {
                section.push(v)
            }
        }
    }
    let count = section.len();
    let loose = piece == 2;
    let mut rng = super::Rng::new(3731 + piece as u64);
    let mut ends = [Vec::new(), Vec::new()];
    for (end, ring) in ends.iter_mut().enumerate() {
        let sign = 2. * end as f32 - 1.;
        let cracked = loose || end == piece;
        for &(v, n) in &section {
            let x = v.0;
            let chip = if cracked {
                rng.range(0.0006, 0.004)
            } else {
                0.
            };
            let dz = if cracked {
                rng.range(-0.006, 0.006)
            } else {
                0.
            };
            let (p, normal) = match piece {
                0 | 1 => {
                    let (z, h) = match (piece, end) {
                        (0, 0) => (
                            -3.786 - 0.34 * x - 0.022 * (x * 36.).sin() + dz,
                            0.081 - 0.077 * x,
                        ),
                        (0, 1) => (-3.502, 0.085),
                        (1, 0) => (-7.498, 0.084),
                        _ => (
                            -7.176 - 0.40 * x + 0.019 * (x * 29.).sin() + dz,
                            0.064 + 0.077 * x,
                        ),
                    };
                    (V(x, h + v.1, z), n)
                }
                _ => {
                    let z = -5.946
                        + 0.17 * sign
                        + 0.164 * (x - 0.107)
                        + dz
                        + 0.012 * (x * 44. + sign).sin();
                    let p = V(
                        x - 0.074 - 0.164 * (z + 5.946),
                        0.021 + v.1 + 0.11 * x - 0.187 * (z + 5.946),
                        z,
                    );
                    (
                        p,
                        V(n.0 - 0.11 * n.1, n.1, 0.164 * n.0 + 0.187 * n.1).unit(),
                    )
                }
            };
            ring.push((p - normal * chip, normal));
        }
    }
    for i in 0..count - 1 {
        let (a, na) = ends[0][i];
        let (b, nb) = ends[0][i + 1];
        let (c, nc) = ends[1][i];
        let (d, nd) = ends[1][i + 1];
        triangle(m, skin, [a, c, b], Some([na, nc, nb]), !loose);
        triangle(m, skin, [c, d, b], Some([nc, nd, nb]), !loose);
    }
    for (end, ring) in ends.iter().enumerate() {
        let sign = 2. * end as f32 - 1.;
        let axis = V(0., 0., sign);
        let cracked = loose || end == piece;
        let center =
            ring.iter().fold(V::default(), |acc, &(p, _)| acc + p) / count as f32 - V::UP * 0.025;
        let lip: Vec<_> = ring
            .iter()
            .map(|&(p, _)| p.lerp(center, rng.range(0.07, 0.15)) + axis * rng.range(0.004, 0.015))
            .collect();
        let start = m.vertices.len();
        let mut face = |a, b, c| {
            let ps = if end == 0 { [a, b, c] } else { [a, c, b] };
            triangle(m, skin, ps, (!cracked).then_some([axis; 3]), !loose)
        };
        for i in 0..count {
            let j = (i + 1) % count;
            if cracked {
                face(ring[i].0, ring[j].0, lip[i]);
                face(lip[i], ring[j].0, lip[j]);
            } else {
                face(ring[i].0, ring[j].0, center);
            }
        }
        if cracked {
            // The three side stations bound uneven courses of aggregate.
            // Connect adjacent rows by short diagonals, never a radial fan
            // converging at a single visible point in the fracture.
            let mut above = lip[3..count - 3].to_vec();
            for (row, intervals) in [(2, 9), (1, 7), (0, 1)] {
                let left = lip[row];
                let right = lip[count - 1 - row];
                let mut below = vec![left];
                for i in 1..intervals {
                    let t = (i as f32 + rng.range(-0.22, 0.22)) / intervals as f32;
                    let p = left.lerp(right, t)
                        + V::UP * rng.range(-0.011, 0.011)
                        + axis * rng.range(-0.018, 0.006);
                    below.push(p);
                }
                below.push(right);
                let (mut i, mut j) = (0, 0);
                while i + 1 < above.len() || j + 1 < below.len() {
                    if j + 1 == below.len()
                        || (i + 1 < above.len()
                            && (above[i + 1] - below[j]).len() < (above[i] - below[j + 1]).len())
                    {
                        face(above[i], above[i + 1], below[j]);
                        i += 1;
                    } else {
                        face(above[i], below[j + 1], below[j]);
                        j += 1;
                    }
                }
                above = below;
            }
            // Leave the rim sharp. Soften only adjoining facets of the
            // fracture, without sharing their lightmap coordinates.
            let surface = &mut m.vertices[start..];
            let normals: Vec<_> = surface
                .iter()
                .map(|v| {
                    let mut sum = v.n;
                    for other in surface.iter() {
                        if (v.p - other.p).len() < 1e-6 && v.n.dot(other.n) > 0.32 {
                            sum = sum + other.n;
                        }
                    }
                    v.n.lerp(sum.unit(), 0.72).unit()
                })
                .collect();
            for (v, n) in surface.iter_mut().zip(normals) {
                v.n = n;
            }
        }
    }
}

// Test the whole horizontal footprint, including broken faces below water.
// The rock's bounding circle also covers the longest possible aggregate axis.
pub(super) fn overlaps([a, b, c]: [V; 3], p: V, r: f32) -> bool {
    let mut sides = [0.; 3];
    for (i, (start, end)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
        let mut edge = end - start;
        let mut rel = p - start;
        edge.1 = 0.;
        rel.1 = 0.;
        sides[i] = edge.cross(rel).1;
        let near = rel - edge * (rel.dot(edge) / edge.dot(edge).max(1e-12)).clamp(0., 1.);
        if near.dot(near) <= r * r {
            return true;
        }
    }
    sides.iter().all(|&d| d > 0.) || sides.iter().all(|&d| d < 0.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_gravel_clear_even_along_vertical_walls() {
        let a = V(0., 0., 0.);
        let b = V(0., 0., 1.);
        let c = V(1., 0., 0.);
        assert!(overlaps([a, b, c], V(0.4, 1., 0.25), 0.01));
        assert!(overlaps([a, b, V::UP], V(-0.01, 0., 0.4), 0.02));
        assert!(!overlaps([a, b, c], V(-0.1, 0., 0.4), 0.02));
        assert!(!overlaps([a, b, V::UP], V(0., 0., 1.5), 0.02));
    }

    #[test]
    fn paving_rubble_stays_clear_of_the_broken_kerb() {
        use crate::scene::Material;
        let mut concrete = Mesh::default();
        super::super::washout::remnants(&mut concrete);
        let mut mesh = Mesh::default();
        crate::street::drift(&mut mesh);
        let start = mesh.vertices.len();
        super::super::washout::remnants(&mut mesh);
        super::super::woodland(&mut mesh);
        assert!(
            mesh.vertices[start..]
                .iter()
                .any(|v| v.material == Material::Stone.raw())
        );
        // Bin by depth along the road. Testing every pebble vertex
        // against the entire bank would dominate a debug test run.
        let bin = |z: f32| (z * 50.).floor() as i32;
        let mut faces = std::collections::HashMap::new();
        for f in concrete.vertices.chunks_exact(3) {
            let tri = [f[0].p, f[1].p, f[2].p];
            let zs = tri.map(|p| bin(p.2));
            for z in *zs.iter().min().unwrap() - 1..=*zs.iter().max().unwrap() + 1 {
                faces.entry(z).or_insert_with(Vec::new).push(tri);
            }
        }
        let mut hits = Vec::new();
        for v in &mesh.vertices {
            if v.p.0 < 4.24
                || (v.p.2 + 5.5).abs() > 2.
                || !matches!(
                    Material::decode(v.material),
                    Some(Material::Stone | Material::Grit)
                )
            {
                continue;
            }
            if faces
                .get(&bin(v.p.2))
                .is_some_and(|near| near.iter().any(|&tri| overlaps(tri, v.p, 0.0001)))
            {
                hits.push(v.p);
            }
        }
        assert!(
            hits.is_empty(),
            "{} hits: {:?}",
            hits.len(),
            &hits[..hits.len().min(4)]
        );
    }

    #[test]
    fn rolled_nose_stays_above_the_soil() {
        for (point, n) in crown() {
            if n.0 < 0. {
                for side in [-1., 1.] {
                    assert!(0.083 + point.1 > super::super::soil(side, point.0, 0.));
                }
            }
        }
    }
}
