//! Narrow sand drifts along the actual intersection with the bed. Only the
//! contact strip needs finer triangles than the existing sand surface.
use super::{Mesh, Rng, Skin, V, gravel, rock::Relief, sand_height};
use std::ops::Range;

// Horizontal reach in units of the characteristic grain scale.
const REACH: f32 = 10.;

pub(super) fn settle(mesh: &mut Mesh, rocks: Range<usize>, root: Range<usize>, relief: &Relief) {
    // Independent distributions: a different rock never moves the grains
    // under the shrimp. The low root gets a finer, shallower deposit.
    strip(mesh, rocks, 0.026, 0.019, 9167, Some(relief));
    strip(mesh, root, 0.008, 0.007, 67284, None);
}

// Intersect the linear clearance field used for shading with zero. A branch
// wholly above the sand leaves no trace, even if it casts a long shadow.
fn contact(mesh: &Mesh, tri: &[u32]) -> Option<(V, V)> {
    let vertices = [tri[0], tri[1], tri[2]].map(|i| &mesh.vertices[i as usize]);
    let h = vertices.map(|v| {
        if v.material == 1. {
            v.uv[1]
        } else {
            v.jaw_gill[0]
        }
    });
    let mut first = None;
    for i in 0..3 {
        let j = (i + 1) % 3;
        if (h[i] > 0.) != (h[j] > 0.) {
            let p = vertices[i].p.lerp(vertices[j].p, h[i] / (h[i] - h[j]));
            if let Some(a) = first {
                return Some((a, p));
            }
            first = Some(p);
        }
    }
    None
}

// Keep the irregular pockets fixed in world space, independent of tessellation.
fn pocket(x: f32, z: f32) -> f32 {
    (0.48
        + 0.26 * (x * 0.091 + z * 0.118).sin()
        + 0.23 * (x * 0.26 + z * 0.1).sin() * (z * 0.25 - x * 0.07).cos()
        + 0.13 * (x * 0.61 - z * 0.27).sin()
        + 0.10 * (x * 0.93 + z * 0.79).cos())
    .clamp(0., 1.)
}

// Size the temporary grid to this feature alone. Two guard cells allow
// neighbour reads for normals and quads at the far ends of the strip.
fn contact_distances(segments: &[(V, V)], step: f32, scale: f32) -> (V, usize, Vec<f32>) {
    let (mut lo, mut hi) = segments[0];
    for &(a, b) in segments {
        for p in [a, b] {
            lo.0 = lo.0.min(p.0);
            lo.2 = lo.2.min(p.2);
            hi.0 = hi.0.max(p.0);
            hi.2 = hi.2.max(p.2);
        }
    }
    let radius = (REACH * scale / step).ceil() as usize;
    let pad = radius + 2;
    let width = ((hi.0 - lo.0) / step).ceil() as usize + 2 * pad + 1;
    let rows = ((hi.2 - lo.2) / step).ceil() as usize + 2 * pad + 1;
    let mut squared = vec![f32::INFINITY; width * rows];
    // Take the nearest crossing so overlapping boulders and densely
    // tessellated sections cannot pile up extra layers.
    for &(a, b) in segments {
        let count = ((b - a).len() / step).ceil().max(1.) as usize;
        for k in 0..=count {
            let p = (a.lerp(b, k as f32 / count as f32) - lo) / step;
            let (x, z) = (p.0 + pad as f32, p.2 + pad as f32);
            let (i, j) = (x.round() as usize, z.round() as usize);
            for v in j - radius..=j + radius {
                for u in i - radius..=i + radius {
                    let d = &mut squared[v * width + u];
                    *d = d.min((x - u as f32).powi(2) + (z - v as f32).powi(2));
                }
            }
        }
    }
    (lo - V(1., 0., 1.) * (pad as f32 * step), width, squared)
}

fn strip(
    mesh: &mut Mesh,
    faces: Range<usize>,
    step: f32,
    scale: f32,
    seed: u64,
    relief: Option<&Relief>,
) {
    let segments: Vec<_> = mesh.indices[faces]
        .chunks_exact(3)
        .filter_map(|t| contact(mesh, t))
        .collect();
    if segments.is_empty() {
        return;
    }
    let (lo, width, squared) = contact_distances(&segments, step, scale);
    let mut rng = Rng::new(seed);
    let mut ids = vec![u32::MAX; squared.len()];
    let mut chips = Vec::new();
    for (k, d2) in squared.into_iter().enumerate() {
        let d = d2.sqrt() * step / scale;
        if d > REACH {
            continue;
        }
        let x = lo.0 + (k % width) as f32 * step;
        let z = lo.2 + (k / width) as f32 * step;
        let mut p = V(x, sand_height(x, z), z);
        // Discard buried interiors, leaving a margin at steep faces.
        if let Some(r) = relief
            && r.cover(p) > 0.18
            && [V(0.08, 0., 0.), V(0., 0., 0.08)]
                .iter()
                .all(|&v| r.cover(p + v) > 0.12 && r.cover(p - v) > 0.12)
        {
            continue;
        }
        let g = pocket(x / scale, z / scale);
        let amount = (1. - d / (5.7 + 4.2 * g)).max(0.);
        // The outer edge ends below the bed instead of leaving coplanar faces.
        let rise = scale * ((0.29 + 2.95 * g) * amount.powf(1.45) - 0.15);
        p.1 += rise;
        ids[k] = mesh.vertices.len() as u32;
        let sand = Skin::new(0, V(1. - amount, 1., 1.));
        mesh.vertices.push(sand.v(p, V::UP, 0., 0., 0.));
        if rise > 0. && rng.f() < amount * (0.03 + 0.39 * g * g) {
            chips.push((p, scale * (0.36 + rng.f().powi(4))));
        }
    }
    for (k, &a) in ids.iter().enumerate() {
        if a == u32::MAX {
            continue;
        }
        let (b, c, d) = (ids[k + 1], ids[k + width], ids[k + width + 1]);
        if ![b, c, d].contains(&u32::MAX) {
            mesh.indices.extend([a, b, c, b, d, c]);
        }
        let y = |i: usize| mesh.vertices[ids[i] as usize].p.1;
        if ![ids[k - 1], b, ids[k - width], c].contains(&u32::MAX) {
            mesh.vertices[a as usize].n =
                V(y(k - 1) - y(k + 1), 2. * step, y(k - width) - y(k + width)).unit();
        }
    }
    for (p, r) in chips {
        gravel::chip(mesh, &mut rng, p, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habitat::{Floor, rocks, wood};

    #[test]
    fn only_crossings_seed_a_drift() {
        let mut mesh = Mesh::default();
        let skin = Skin::new(1, V::UP);
        for (x, h) in [(0., -0.1), (1., 0.1), (2., 0.3), (3., 0.2)] {
            mesh.vertices.push(skin.v(V(x, h, 0.), V::UP, 0., h, 0.));
        }
        assert_eq!(contact(&mesh, &[1, 2, 3]), None);
        let (a, b) = contact(&mesh, &[0, 1, 3]).unwrap();
        assert!((a.0 - 0.5).abs() < 1e-6 && (b.0 - 1.).abs() < 1e-6);
    }

    #[test]
    fn shallow_drifts_support_feet_and_leave_the_open_channel_clear() {
        let mut mesh = Mesh::default();
        let relief = rocks(&mut mesh);
        let rock_end = mesh.indices.len();
        wood::fallen_root(&mut mesh);
        let root_end = mesh.indices.len();
        settle(&mut mesh, 0..rock_end, rock_end..root_end, &relief);
        mesh.floor_detail = rock_end..mesh.indices.len();
        let floor = Floor::new(&mesh);
        let mut supported = [0; 2];
        for tri in mesh.indices[root_end..].chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
            if a.material != 0. {
                continue;
            }
            let p = (a.p + b.p + c.p) / 3.;
            let at_root = (1.25..3.1).contains(&p.0) && p.2 > 1.9;
            let rise = p.1 - sand_height(p.0, p.2);
            assert!(rise < if at_root { 0.023 } else { 0.062 });
            if rise > 0.004 && (floor.height(p) - p.1).abs() < 1e-5 {
                supported[usize::from(at_root)] += 1;
            }
        }
        assert!(supported.iter().all(|&n| n > 100), "{supported:?}");
        let channel = V(0., 0., 0.);
        assert_eq!(floor.height(channel), sand_height(0., 0.));
    }
}
