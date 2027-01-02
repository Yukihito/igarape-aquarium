// Individual leaves for the overhanging part of the west bank. Pick the
// detail level once, from the closest approach along the walk, not the camera.
use super::{Mesh, Rng, Spray, TAU, V, rod};
use crate::scene::Material as Mat;

fn distance(p: V) -> f32 {
    V((p.0.abs() - 4.04).max(0.), p.1 - 1.27, (p.2 + 10.5).min(0.)).len()
}

pub(super) fn near_path(s: &Spray) -> bool {
    distance(s.base + s.stem * 0.5) < 2.70
}

fn lateral(axis: V) -> V {
    axis.cross(if axis.1.abs() < 0.98 {
        V::UP
    } else {
        V(1., 0., 0.)
    })
    .unit()
}

// The two halves curl away from a curved midrib. Store actual transverse
// distance in leaf lengths so the side veins don't pinch at the end.
pub(super) fn blade(m: &mut Mesh, rng: &mut Rng, p: V, dir: V, length: f32, tint: V) {
    let side = lateral(dir);
    let up = side.cross(dir);
    let width = rng.range(0.208, 0.313);
    let arch = rng.range(0.047, 0.171);
    let fold = rng.range(-0.18, 0.39);
    let roll = rng.range(-0.64, 0.64);
    let twist = rng.range(-0.65, 0.65);
    let bend = rng.range(-0.089, 0.089);
    let skin = Mat::CrownLeaf.skin(tint);
    let steps = match distance(p) / length {
        d if d < 12. => 16,
        d if d < 19. => 9,
        _ => 5,
    };
    let start = m.vertices.len() as u32;
    m.vertices.push(skin.v(p, up, 0., 0., 0.));
    for j in 1..steps {
        let t = j as f32 / steps as f32;
        let (sn, cs) = (roll + twist * (t - 0.5)).sin_cos();
        let across = side * cs + up * sn;
        let n = across.cross(dir);
        let hump = 4. * t * (1. - t);
        let mid = dir * t + (side * bend + up * arch) * hump;
        let tangent = dir + (side * bend + up * arch) * (4. - 8. * t);
        let spread = width * hump.sqrt() * (0.69 + 0.58 * t) * (1. - 0.37 * t.powi(6));
        let notch = if steps > 6 && j % 2 == 0 { 0.90 } else { 1. };
        for x in [-1., 0., 1.] {
            let w = spread * x * notch * rng.range(0.942, 1.045);
            let slope = fold * x + 0.14 * (t * 10. + roll).sin();
            let tooth = if steps > 6 && j % 2 == 1 { 0.12 } else { 0. };
            let q = mid + (across + n * slope) * w + dir * (tooth * w.abs());
            let normal = (across + n * slope).cross(tangent + n * (twist * w)).unit();
            m.vertices.push(skin.v(p + q * length, normal, w, t, 0.));
        }
        let k = m.vertices.len() as u32 - 3;
        if j == 1 {
            m.indices.extend([start, k + 1, k, start, k + 2, k + 1]);
        } else {
            for a in [k - 3, k - 2] {
                m.indices.extend([a, a + 1, a + 3, a + 3, a + 1, a + 4]);
            }
        }
    }
    let tip = m.vertices.len() as u32;
    m.vertices.push(skin.v(
        p + dir * length,
        (up + dir * (4. * arch)).unit(),
        0.,
        1.,
        0.,
    ));
    m.indices
        .extend([tip - 3, tip - 2, tip, tip - 2, tip - 1, tip]);
}

pub(super) fn shoot(m: &mut Mesh, rng: &mut Rng, s: &Spray) {
    let start = m.vertices.len();
    let axis = s.stem.unit();
    let right = lateral(axis);
    let front = axis.cross(right);
    let scale = s.width.min(s.stem.len()).min(0.49) / 0.49;
    let phase = rng.range(0., TAU);
    let stem = Mat::Twig.skin(V(0.351, 0.322, 0.271));
    let twig = Mat::Twig.skin(V(0.388, 0.352, 0.224));
    let stalk = Mat::Twig.skin(V(0.46, 0.51, 0.21));
    let count = (s.stem.len() * 8.).round() as usize + 3;
    // Keep a continuous stem through the forks. Round over the junction
    // with the supporting branch, then thin out towards the new growth.
    let joint = |i: usize| {
        let t = i as f32 / count as f32;
        let bow = right * phase.cos() + front * phase.sin();
        s.base + s.stem * (0.81 * t) + bow * (scale * 0.031 * (t * 4.1).sin())
    };
    m.grid(5, count, |i, j| {
        let (sn, cs) = (TAU * (i % 5) as f32 / 5.).sin_cos();
        let n = right * sn + front * cs;
        let t = j as f32 / count as f32;
        let r = (0.0044 - 0.0027 * t) * scale;
        stem.v(joint(j) + n * r, n, 0., t, 0.)
    });
    for i in 1..=count {
        let t = i as f32 / count as f32;
        let (sn, cs) = (phase + 2.4 * i as f32 + rng.range(-0.27, 0.27)).sin_cos();
        let radial = right * sn + front * cs;
        let b = joint(i);

        // A tapering fan of side shoots, with one terminal shoot.
        let run = s.width * rng.range(0.31, 0.49) * (1. - 0.43 * t * t);
        let tip = if i == count {
            s.base + s.stem * 0.93
        } else {
            b + radial * run + s.stem * (0.25 - 0.14 * t) + V::UP * (run * 0.12)
        };
        let dir = (tip - b).unit();
        let side = lateral(dir);
        let rise = side.cross(dir);
        let bank = rng.range(-0.87, 0.87);
        let leaves = ((tip - b).len() / (scale * 0.044)).round() as usize + 2;
        let node_at = |j: usize| {
            let v = j as f32 / leaves as f32;
            let shift = if j == 0 {
                0.
            } else if j % 2 == 0 {
                0.003
            } else {
                -0.003
            };
            b.lerp(tip, v) + (rise * (v * (1. - v) * 0.065) + side * shift) * scale
        };
        m.grid(3, leaves, |i, j| {
            let (sn, cs) = (TAU * (i % 3) as f32 / 3.).sin_cos();
            let n = side * cs + rise * sn;
            let v = j as f32 / leaves as f32;
            let r = (0.0031 - v * 0.002) * scale;
            twig.v(node_at(j) + n * r, n, 0., v, 0.)
        });
        let tone = rng.range(0.83, 1.07) * (0.86 + 0.2 * t);
        for j in 1..=leaves {
            let v = j as f32 / leaves as f32;
            let sign = if j % 2 == 0 { 1. } else { -1. };
            let node = node_at(j);
            let (sn, cs) = (bank + v * 0.61 + rng.range(-0.51, 0.51)).sin_cos();
            let fan = (side * cs + rise * sn) * sign;
            let aim =
                (fan * (1.1 - 0.67 * v) + dir * (0.27 + 0.55 * v) + V::UP * rng.range(-0.42, 0.28))
                    .unit();
            let root = node + (aim + V::UP * 0.28) * (scale * rng.range(0.011, 0.023));
            rod(m, stalk, node, root, 0.0012 * scale, 0.00086 * scale, 3);
            let length = rng.range(0.094, 0.151) * scale * (1. - 0.22 * v.powi(4));
            let color = V(0.36 + 0.065 * v, 0.517 + 0.054 * v, 0.196)
                * (tone * s.tint.1 * rng.range(0.88, 1.17));
            blade(m, rng, root, aim, length, color);
        }
    }
    // A single displacement field keeps joints and petioles attached.
    let anchor = super::wind_anchor(s.base);
    for v in &mut m.vertices[start..] {
        v.jaw_gill = anchor;
        v.motion = (v.p - s.base).len().min(1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_of_a_leaf_share_the_midrib_from_stalk_to_tip() {
        let mut rng = Rng::new(614);
        for y in [2.1, 3., 4.] {
            let mut m = Mesh::default();
            let root = V(-4.5, y, -8.);
            let axis = V(0.3, 0.1, -1.).unit();
            blade(&mut m, &mut rng, root, axis, 0.12, V(0.4, 0.5, 0.2));
            let mut rib = m.vertices.iter().enumerate().filter(|(_, v)| v.uv[0] == 0.);
            let (mut prev, base) = rib.next().unwrap();
            assert_eq!(base.p, root);
            for (next, _) in rib {
                let mut sides = [false; 2];
                for tri in m.indices.chunks_exact(3) {
                    if tri.contains(&(prev as u32)) && tri.contains(&(next as u32)) {
                        for &i in tri {
                            let x = m.vertices[i as usize].uv[0];
                            if x != 0. {
                                sides[usize::from(x > 0.)] = true;
                            }
                        }
                    }
                }
                assert_eq!(sides, [true; 2]);
                prev = next;
            }
            assert_eq!(m.vertices[prev].p, root + axis * 0.12);
        }
    }
}
