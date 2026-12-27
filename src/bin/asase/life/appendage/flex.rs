// De Vivo et al. (2021), supplementary table 1, A. canadensis.
// Difference between extended and contracted dorsal angles, P1–2 through
// P13–14 (unknown). Preserve the hook in the reference mesh. These are
// excursion budgets, not absolute angles to add to that curved pose.
use super::{V, section};
use crate::abi::Pose;

const TRAVEL: [f32; 13] = [
    14., 22., 20., 18., 16., 22., 18., 19., 12., 18., 12., 20., 0.,
];

#[derive(Clone, Copy)]
struct Rotation(V, f32);

impl Rotation {
    fn about(axis: V, degrees: f32) -> Self {
        let (s, c) = (0.5 * degrees.to_radians()).sin_cos();
        Self(axis * s, c)
    }

    fn compose(self, local: Self) -> Self {
        Self(
            self.0 * local.1 + local.0 * self.1 + self.0.cross(local.0),
            self.1 * local.1 - self.0.dot(local.0),
        )
    }

    fn apply(self, p: V) -> V {
        p + self.0.cross(self.0.cross(p) + p * self.1) * 2.
    }
}

// Timing is inferred. Mostly carry the appendages half tucked. Reach
// gradually, close faster and relax. A small delay propagates distally.
// Sampling absolute time keeps replay, single-stepping and shadows in sync.
fn pulse(t: f32, start: f32, peak: f32, end: f32) -> f32 {
    let x = if t < peak {
        (t - start) / (peak - start)
    } else {
        (end - t) / (end - peak)
    };
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn chain(id: usize, time: f32, side: f32) -> [(Rotation, V); 13] {
    let clock = time * (1. + id as f32 * 0.057) + id as f32 * 3.93;
    let phase = clock + 0.34 * (0.68 * clock).sin() + 0.21 * (1.17 * clock).sin();
    let lead = side * 0.045 * (1.37 * clock + 0.7).sin();
    let mut rotation = Rotation(V::default(), 1.);
    let mut offset = V::default();
    std::array::from_fn(|i| {
        let distal = i as f32 / 12.;
        let t = (phase + lead - 0.17 * distal).rem_euclid(10.8);
        let reach = pulse(t, 0.36, 1.76, 2.36) + 0.61 * pulse(t, 5.9, 6.85, 7.65);
        let close = pulse(t, 1.98, 2.61, 4.18) + 0.46 * pulse(t, 7.09, 7.94, 9.18);
        let idle = 0.033 * (1.79 * clock - 1.2 * distal + side * 0.52).sin()
            + 0.021 * (3.04 * clock + side * 1.45 - 0.82 * distal).sin();
        let flex = idle + 0.185 * close - 0.235 * reach;
        let b = section(side, i + 2, 0.);
        // The pivot lies ~80% of the way up from the ventral edge.
        let pivot = b.p - b.ventral * (0.6 * b.h);
        let mut hinge = Rotation::about(-b.across, TRAVEL[i] * flex);
        if i == 0 {
            // A little abduction at the shaft; no side swing at the tip.
            hinge = Rotation::about(
                -V::UP,
                side * (0.9 + 2.0 * reach + 2.6 * close + 0.46 * (1.6 * clock).sin()),
            )
            .compose(hinge);
        }
        let next = rotation.compose(hinge);
        offset = offset + rotation.apply(pivot) - next.apply(pivot);
        rotation = next;
        (rotation, offset)
    })
}

// A trunk frame uses only center.xyz and attitude.xyz. Its remaining
// 14 floats fit both unit quaternions and translations for one pair of
// podomeres, keeping the whole Metal constant buffer below 4096 bytes.
// See appendagePose in asase.metal. P1 stays fixed to the head.
pub(in crate::life) fn sample(frames: &mut [Pose; 13], id: usize, time: f32) {
    let left = chain(id, time, -1.);
    let right = chain(id, time, 1.);
    for (i, frame) in frames.iter_mut().enumerate() {
        let (l, a) = left[i];
        let (r, b) = right[i];
        frame.breathing = crate::four(l.0, l.1);
        frame.pelvic = crate::four(r.0, r.1);
        frame.center[3] = a.0;
        frame.attitude[3] = b.0;
        frame.gaze = [a.1, a.2, b.1, b.2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::Vertex;
    use crate::{
        Mesh,
        life::{appendage, cuticle, part},
    };

    // Exercise the transfer layout and interpolation used in Metal.
    fn deform(v: &Vertex, frames: &[Pose; 13]) -> (V, V) {
        let transform = |bone: usize| {
            if bone == 0 {
                return (v.p, v.n);
            }
            let j = &frames[bone - 1];
            let (q, d) = if v.p.2 > 0. {
                (j.pelvic, V(j.attitude[3], j.gaze[2], j.gaze[3]))
            } else {
                (j.breathing, V(j.center[3], j.gaze[0], j.gaze[1]))
            };
            let r = Rotation(V(q[0], q[1], q[2]), q[3]);
            (r.apply(v.p) + d, r.apply(v.n))
        };
        let [bone, w] = v.uv;
        let (p, n) = transform(bone as usize);
        if w == 0. {
            return (p, n);
        }
        let (p2, n2) = transform(bone as usize + 1);
        (p.lerp(p2, w), n.lerp(n2, w).unit())
    }

    #[test]
    fn reach_and_curl_pivot_at_the_dorsal_hinges() {
        for side in [-1., 1.] {
            let tip = section(side, 14, 1.).p;
            let mut far = f32::NEG_INFINITY;
            let mut near = f32::INFINITY;
            for k in 0..660 {
                let mut parent = (Rotation(V::default(), 1.), V::default());
                let poses = chain(0, k as f32 / 60., side);
                for (i, (q, offset)) in poses.into_iter().enumerate() {
                    let b = section(side, i + 2, 0.);
                    let pivot = b.p - b.ventral * (0.6 * b.h);
                    let (prev, shift) = parent;
                    assert!((prev.apply(pivot) + shift - q.apply(pivot) - offset).len() < 1e-6);
                    let swing = prev.apply(b.axis).dot(q.apply(b.axis));
                    assert!(swing >= (TRAVEL[i] + 0.2).to_radians().cos());
                    parent = (q, offset);
                }
                let x = (parent.0.apply(tip) + parent.1).0;
                near = near.min(x);
                far = far.max(x);
            }
            assert!(far > tip.0 + 0.01 && near < tip.0 - 0.01);
        }
    }

    #[test]
    fn moving_shell_stays_attached_and_clear_of_opposite_teeth() {
        let mut head = Mesh::default();
        let skin = part(0, 4, V::UP);
        cuticle::body(&mut head, 0, skin.tint);
        for side in [-1., 1.] {
            let rim = cuticle::socket(&head, 0, side);
            let mut m = Mesh::default();
            appendage::build(&mut m, skin, side, &rim);
            for v in &m.vertices {
                let [bone, w] = v.uv;
                assert_eq!(bone.fract(), 0.);
                assert!((0.0..=1.).contains(&w) && (0.0..=13.).contains(&(bone + w)));
            }
            let mut verts = Vec::with_capacity(m.vertices.len());
            for t in [
                0., 1.4, 1.8, 2.25, 2.58, 6.2, 8., 12.3, 13.5, 22.8, 24.7, 35., 46., 478.08,
                607.56, 1039.56,
            ] {
                let mut frames = [Pose::default(); 13];
                sample(&mut frames, 0, t);
                verts.clear();
                verts.extend(m.vertices.iter().map(|v| deform(v, &frames)));
                for (i, v) in rim.iter().enumerate() {
                    assert_eq!(verts[i], (v.p, v.n));
                }
                for (p, _) in &verts {
                    assert!(side * p.2 > 0.0005, "t={t} {p:?}");
                }
                for tri in m.indices.chunks_exact(3) {
                    let [(a, x), (b, y), (c, z)] = [0, 1, 2].map(|i| verts[tri[i] as usize]);
                    assert!(
                        (b - a).cross(c - a).dot(x + y + z) > 0.,
                        "fold at {tri:?} {a:?} t={t}"
                    );
                }
            }
        }
    }
}
