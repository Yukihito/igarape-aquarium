//! Loose fragments. Keep the geometry in world space so the feet, feelers
//! and waterline sample the same worn edges that appear in close-up.
use super::{Mesh, Rng, Skin, TAU, V, ease};

struct Chip {
    cuts: [V; 7],
    wear: f32,
}

impl Chip {
    fn new(rng: &mut Rng, r: f32) -> Self {
        // Five uneven breaks around the rim, two oblique breaks on the crown.
        // A plane is stored as its unit normal divided by its distance.
        let phase = rng.range(0., TAU);
        // Thin flakes have a broader broken face on top than the
        // heavier stones along the rim of the hollow.
        let flake = 1. - ease((r - 0.010) / 0.0025);
        // Leave a broad scar on one side of the larger chunks.
        let fracture = ease((r - 0.012) / 0.009);
        let cuts = std::array::from_fn(|i| {
            let (angle, slope, depth) = if i < 5 {
                (
                    phase + i as f32 * TAU / 5.,
                    rng.range(-0.48, 0.54),
                    rng.range(0.71, 1.04) - if i == 0 { 0.19 * fracture } else { 0. },
                )
            } else {
                (
                    phase + (i - 5) as f32 * 2.64,
                    rng.range(0.55 + 0.40 * flake, 1.55 + 1.05 * flake),
                    rng.range(0.75, 1.01),
                )
            };
            let (s, c) = (angle + rng.range(-0.38, 0.38)).sin_cos();
            V(c, slope, s).unit() / depth
        });
        Self {
            cuts,
            wear: rng.range(0.09, 0.24),
        }
    }

    fn surface(&self, dir: V) -> (V, V) {
        // Intersect the unit ball with the fracture planes. Blend their
        // inverse radii across a narrow bevel. Its gradient gives a smooth
        // normal without averaging across unrelated triangles.
        let mut inv = 1.;
        let mut grad = dir;
        for plane in self.cuts {
            let h = plane.dot(dir) - inv;
            if h >= self.wear {
                inv += h;
                grad = plane;
            } else if h > -self.wear {
                let w = 0.5 + 0.5 * h / self.wear;
                inv += self.wear * w * w;
                grad = grad.lerp(plane, w);
            }
        }
        // The blend is evaluated on the unit sphere, so only its
        // tangential derivative changes the radial part of the normal.
        (dir / inv, grad + dir * (inv - grad.dot(dir)))
    }
}

pub(super) fn build(m: &mut Mesh, base: V, r: f32, skin: Skin, tilt: f32, angle: f32) {
    // Local randomness must not change the placement of any later stones.
    let seed = (u64::from(base.0.to_bits()) << 32) | u64::from(base.2.to_bits());
    let mut rng = Rng::new(seed);
    let chip = Chip::new(&mut rng, r);
    let grit = skin.mat == 18;
    let (sa, ca) = if grit { rng.range(0., TAU) } else { angle }.sin_cos();
    let along = V(ca, 0., sa);
    let side = V(-sa, 0., ca);
    let length = rng.range(1.32, 1.59);
    let width = rng.range(0.78, 1.03);
    let height = if grit { 0.52 } else { 0.67 };
    let vertex = |dir| {
        let (d, n) = chip.surface(dir);
        let p = along * (length * d.0) + side * (width * d.2) + V::UP * (height * d.1 + tilt * d.2);
        // Inverse transpose of the scale and shear, including the tilted bed.
        let ny = n.1 / height;
        let normal = along * (n.0 / length) + side * ((n.2 - tilt * ny) / width) + V::UP * ny;
        skin.v(base + p * r, normal.unit(), 0., 0.5 + 0.5 * d.1, 0.)
    };

    // Share the poles and wrap the rings. Concentrate vertices above the
    // buried foot, reserving the finest silhouette for the larger fragments.
    let (sides, rows) = if r < 0.0045 {
        (9, 2)
    } else if r < 0.0075 {
        (11, 3)
    } else if r < 0.011 {
        (14, 4)
    } else if r < 0.018 {
        (19, 6)
    } else {
        (24, 8)
    };
    // Larger pieces can overhang a steep lip. Their undersides are also
    // visible on the freestanding specimen mount.
    let lower = if r >= 0.011 { 2 } else { 0 };
    let bottom = m.vertices.len() as u32;
    let top = bottom + 1 + (rows + lower) * sides;
    m.vertices.push(vertex(-V::UP));
    for j in 0..rows + lower {
        let latitude = if j < lower {
            -0.48 - 0.36 * (lower - j) as f32
        } else {
            -0.48 + (std::f32::consts::FRAC_PI_2 + 0.48) * (j - lower) as f32 / rows as f32
        };
        let (y, radius) = latitude.sin_cos();
        let start = bottom + 1 + j * sides;
        for i in 0..sides {
            let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
            m.vertices.push(vertex(V(c * radius, y, s * radius)));
            let a = start + i;
            let b = start + (i + 1) % sides;
            if j == 0 {
                m.indices.extend_from_slice(&[bottom, a, b]);
            } else {
                m.indices
                    .extend_from_slice(&[a - sides, a, b - sides, b - sides, a, b]);
            }
            if j + 1 == rows + lower {
                m.indices.extend_from_slice(&[a, top, b]);
            }
        }
    }
    m.vertices.push(vertex(V::UP));
    mark_waterline(&mut m.vertices[bottom as usize..]);
}

// Stone and grit have no motion. Use that lane for a per-piece flag so
// rasterization and ray hits choose one projection for the entire mesh.
pub(super) fn mark_waterline(piece: &mut [crate::Vertex]) {
    if piece.iter().any(|v| v.p.1 < 0.) && piece.iter().any(|v| v.p.1 >= 0.) {
        for v in piece {
            v.motion = 1.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Material as Mat;
    use std::collections::HashSet;

    #[test]
    fn only_stones_spanning_the_surface_use_the_bank_projection() {
        let mut mesh = Mesh::default();
        for (y, flag) in [(-0.1, 0.), (0., 1.), (0.1, 0.)] {
            let start = mesh.vertices.len();
            let skin = Mat::Stone.skin(super::super::WHITE);
            build(&mut mesh, V(0., y, 0.), 0.02, skin, 0., 0.);
            assert!(mesh.vertices[start..].iter().all(|v| v.motion == flag));
        }
    }

    #[test]
    fn worn_fragments_have_closed_faces_and_outward_unit_normals() {
        let base = V(-3.126, -0.093, 0.662);
        for (i, r) in [0.0014, 0.006, 0.009, 0.0125, 0.032]
            .into_iter()
            .enumerate()
        {
            let mut mesh = Mesh::default();
            let skin = (if i < 2 { Mat::Grit } else { Mat::Stone }).skin(super::super::WHITE);
            build(&mut mesh, base, r, skin, -0.43, 0.8);
            for v in &mesh.vertices {
                assert!((v.n.len() - 1.).abs() < 1e-5);
                assert!(v.n.dot(v.p - base) > 0.);
            }
            let mut edges = HashSet::new();
            for t in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|k| mesh.vertices[k as usize].p);
                assert!((b - a).cross(c - a).dot(a - base) > 0.);
                for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    assert!(edges.insert((i, j)));
                }
            }
            assert!(edges.iter().all(|&(i, j)| edges.contains(&(j, i))));
        }
    }
}
