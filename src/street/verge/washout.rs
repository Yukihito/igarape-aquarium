//! The eroded section of the east shoulder. Distances across the bank
//! are measured from the old road face of the kerb.
use super::{EDGE, Mesh, Rng, Skin, TAU, V, foot, height, rod, soil};
use crate::scene::Material as Mat;

pub(super) fn plants(m: &mut Mesh) {
    let mut rng = Rng::new(8663);
    let mut canopy: Vec<(V, f32)> = Vec::new();
    // Several shoots along each spreading rootstock, with a clear run
    // of mud between colonies. Young shoots stay low below the older leaves.
    for (d, z, age, count) in [
        (0.63, -3.87, 0.64, 3),
        (0.36, -4.06, 1.05, 6),
        (0.14, -4.26, 0.78, 4),
        (0.55, -4.35, 1.15, 6),
        (0.45, -4.59, 0.48, 2),
        (0.51, -5.62, 0.82, 3),
        (0.74, -5.86, 0.62, 2),
        (0.38, -6.14, 0.85, 4),
        (0.22, -6.48, 1.1, 7),
        (0.07, -6.67, 0.57, 3),
        (0.56, -6.66, 1.18, 6),
        (0.45, -6.93, 0.83, 4),
        (0.68, -7.23, 0.53, 2),
        (0.15, -4.76, 0.54, 3),
        (0.92, -6.53, 1.26, 5),
    ] {
        let base = foot(1., d, z);
        let phase = rng.range(0., TAU);
        let tint = V(0.44, 0.58, 0.193) * rng.range(0.8, 1.04);
        for i in 0..count {
            let size = rng.range(0.076, 0.148) * age;
            let mut angle = phase + i as f32 * 2.4 + rng.range(-0.52, 0.52);
            for _ in 0..5 {
                let (x, z) = angle.sin_cos();
                let dir = V(x, 0., z);
                let reach = rng.range(0.06, 0.3) * age;
                let lift = rng.range(0.17, 0.36) * age - reach * 0.24;
                let hub = base + dir * reach + V::UP * lift;
                // Allow overlapping edges, but avoid two leaves occupying
                // the same layer. Try the next gap before giving up.
                if canopy.iter().all(|&(p, r)| {
                    let gap = p - hub;
                    gap.len() + gap.1.abs() * 1.4 > 0.88 * (r + size)
                }) {
                    canopy.push((hub, size));
                    let skin = Mat::Butterbur.skin(tint * rng.range(0.84, 1.11));
                    let tilt = rng.range(-0.22, 0.74) - reach;
                    let first = m.vertices.len();
                    let root = base - V::UP * 0.038;
                    rod(m, skin, root, hub, 0.004 * age, 0.0026 * age, 5);
                    leaf(m, skin, hub, dir, size, tilt);
                    // Rotate the stalk and its pleated blade about the same
                    // point in the soil. Nearby stems share a rootstock.
                    let anchor = super::wind_anchor(root);
                    for v in &mut m.vertices[first..] {
                        v.jaw_gill = anchor;
                        v.motion = v.p.1 - root.1;
                    }
                    break;
                }
                angle += 1.53;
            }
        }
    }
}

// Radially pleated, heart-shaped butterbur leaves.
fn leaf(m: &mut Mesh, skin: Skin, hub: V, dir: V, size: f32, tilt: f32) {
    let across = dir.cross(V::UP);
    m.patch(44, 5, |u, v| {
        let a = (u - 0.5) * 5.94;
        let (sn, cs) = a.sin_cos();
        let edge = 1. + 0.17 * cs + 0.044 * (11. * a).cos() + 0.02 * (23. * a).cos();
        let t = v * edge;
        let radial = dir * cs + across * sn;
        let fold = (11. * a).cos();
        let rise = t * (0.38 - 0.26 * t + tilt * cs + 0.042 * fold);
        let n = (V::UP - dir * tilt
            + radial * (0.52 * t - 0.38)
            + radial.cross(V::UP) * (0.29 * (11. * a).sin()))
        .unit();
        skin.v(hub + (radial * t + V::UP * rise) * size, n, a, v, 0.)
    });
}

// A worn top, chipped bevel and rough sides extending into the bed. Keep
// the original concrete and wet line, without painting joints on loose chips.
fn fragment(m: &mut Mesh, rng: &mut Rng, rim: &[V], depth: f32) {
    let center = rim.iter().fold(V::default(), |sum, &p| sum + p) / rim.len() as f32;
    let scale = depth.min(0.17);
    let skin = Mat::Curb.skin(V(0.65, 0.635, 0.59) * rng.range(0.83, 0.97));
    let at_joint = |p: V| p.2 > -3.51 || p.2 < -7.49;
    let attached = rim.iter().copied().any(at_joint);
    let rings: Vec<_> = rim
        .iter()
        .map(|&p| {
            // Preserve the square factory end against the surviving kerb.
            if at_joint(p) {
                let inset = V(p.0 + (center.0 - p.0) * 0.045, p.1, p.2);
                return [inset, p - V::UP * 0.006, p - V::UP * depth];
            }
            let inset = p.lerp(center, rng.range(0.05, 0.17));
            let edge = p - V::UP * (scale * rng.range(0.035, 0.16));
            let bottom = p.lerp(center, rng.range(0., 0.16)) - V::UP * depth;
            [inset, edge, bottom]
        })
        .collect();
    let mut face = |a: V, b: V, c: V| {
        let n = (b - a).cross(c - a).unit();
        let start = m.vertices.len() as u32;
        for p in [a, b, c] {
            let joint = if attached { p.2 } else { 0. };
            m.vertices
                .push(skin.v(p + V(EDGE, 0., 0.), n, p.1, joint, 0.));
        }
        m.indices.extend([start, start + 1, start + 2]);
    };
    for (i, a) in rings.iter().enumerate() {
        let b = rings[(i + 1) % rings.len()];
        face(center, b[0], a[0]);
        for layer in 0..2 {
            face(a[layer], b[layer], a[layer + 1]);
            face(a[layer + 1], b[layer], b[layer + 1]);
        }
    }
}

pub(super) fn remnants(m: &mut Mesh) {
    let mut rng = Rng::new(654);
    // The two fixed ends still match the 216 mm kerb. Their broken
    // edges slope down towards the water at different angles.
    fragment(
        m,
        &mut rng,
        &[
            V(-0.001, 0.068, -3.778),
            V(0.024, 0.062, -3.821),
            V(0.065, 0.057, -3.835),
            V(0.103, 0.063, -3.824),
            V(0.151, 0.049, -3.858),
            V(0.198, 0.045, -3.868),
            V(0.215, 0.051, -3.841),
            V(0.215, 0.085, -3.502),
            V(-0.001, 0.085, -3.502),
        ],
        0.19,
    );
    fragment(
        m,
        &mut rng,
        &[
            V(-0.001, 0.084, -7.498),
            V(0.215, 0.084, -7.498),
            V(0.215, 0.075, -7.272),
            V(0.172, 0.069, -7.246),
            V(0.115, 0.062, -7.251),
            V(0.084, 0.046, -7.192),
            V(0.024, 0.041, -7.163),
            V(-0.001, 0.058, -7.21),
        ],
        0.19,
    );
    // A single slipped section with one corner below the water.
    fragment(
        m,
        &mut rng,
        &[
            V(-0.038, 0.039, -6.114),
            V(0.031, 0.054, -6.151),
            V(0.136, 0.061, -6.105),
            V(0.171, 0.058, -6.032),
            V(0.129, 0.029, -5.807),
            V(0.086, 0.016, -5.789),
            V(0.04, 0.012, -5.79),
            V(-0.044, -0.009, -5.742),
            V(-0.105, -0.014, -5.751),
        ],
        0.16,
    );
    // Spalls gather at the breaks, leaving the middle of the washout open.
    for (d, z, r) in [
        (0.046, -3.915, 0.078),
        (0.151, -3.898, 0.044),
        (-0.019, -3.986, 0.027),
        (0.037, -3.994, 0.022),
        (-0.082, -3.855, 0.04),
        (0.115, -4.04, 0.037),
        (0.072, -5.638, 0.061),
        (-0.079, -6.162, 0.053),
        (0.147, -7.117, 0.083),
        (0.04, -7.04, 0.05),
        (-0.043, -7.148, 0.031),
    ] {
        let y = if d < 0. {
            height(EDGE + d, z)
        } else {
            soil(1., d, z)
        };
        let mut corners = [V::default(); 5];
        let phase = rng.range(0., TAU);
        for (i, p) in corners.iter_mut().enumerate() {
            let (s, c) = (phase + i as f32 * TAU / 5. + rng.range(-0.4, 0.4)).sin_cos();
            *p = V(d, y, z) + V(c, rng.range(0.08, 0.67), s * 0.8) * (r * rng.range(0.68, 1.2));
        }
        fragment(m, &mut rng, &corners, r * 1.6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_kerb_leaves_the_flooded_channel_open() {
        let mut m = Mesh::default();
        remnants(&mut m);
        let mut exposed = [false; 3];
        for v in &m.vertices {
            assert!(v.n.len() > 0.99 && v.p.len().is_finite());
            assert_eq!(v.uv[0], v.p.1);
            if v.p.1 > 0. {
                let z = v.p.2;
                exposed[0] |= z < -7.;
                exposed[1] |= (-6.3..-5.6).contains(&z);
                exposed[2] |= z > -4.;
            }
        }
        assert!(exposed.into_iter().all(|present| present));
        for face in m.indices.chunks_exact(3) {
            let mut z = face.iter().map(|&i| m.vertices[i as usize].p.2);
            assert!(z.clone().all(|s| s < -5.5) || z.all(|s| s > -4.7));
        }
    }
}
