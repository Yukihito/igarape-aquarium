// De Vivo et al. (2021), supplementary table 1, A. canadensis.
// Difference between extended and contracted dorsal angles, P1–2 through
// P13–14 (unknown). Preserve the hook in the reference mesh. These are
// excursion budgets, not absolute angles to add to that curved pose.
use super::{V, section};
use crate::{
    abi::Pose,
    life::{
        attention::Look,
        gait::{ease, swimmer},
    },
};

mod contact;
pub use contact::Touch;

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

// Swimming posture is inferred. Streamline ahead of a run, tuck at
// low speed and let the near shaft open first on a brief inspection.
// The distal joints follow the base. There is no periodic grasp cycle.
struct Carry {
    extend: [f32; 2],
    tuck: f32,
    look: Look,
}

impl Carry {
    fn new(id: usize, time: f32, now: &Pose, look: Look) -> Self {
        let extend = [0.45, 0.21].map(|lead| {
            let next = swimmer(id, time + lead);
            let run = ease((next.breathing[1] - 0.105) / 0.205);
            let launch = ease((next.pelvic[0] - now.pelvic[3] - 0.10) / 0.6);
            run + (1. - run) * 0.84 * launch
        });
        let tuck = 0.28 + 0.72 * ease((0.12 - now.breathing[1]) / 0.10);
        Self { extend, tuck, look }
    }
}

fn chain(id: usize, time: f32, side: f32, carry: &Carry) -> [(Rotation, V); 13] {
    let clock = time * (1. + id as f32 * 0.057) + id as f32 * 3.93;
    let near = side * carry.look.side;
    // Once the combs take load, idle movements would work the teeth
    // across the midline. Brace both sides until the grip relaxes.
    let brace = ease((carry.look.grasp - 0.5) / 0.35);
    let arm = usize::from(side > 0.);
    let draw = carry.look.draw[arm];
    let probe = carry.look.probe[arm];
    let mut rotation = Rotation(V::default(), 1.);
    let mut offset = V::default();
    std::array::from_fn(|i| {
        let distal = i as f32 / 12.;
        let attention = ease((carry.look.interest - 0.16 * distal + 0.16 * near - 0.16) / 0.66);
        let [base, tip] = carry.extend;
        let extend = base + (tip - base) * distal;
        let reach = extend + ((0.68 + 0.27 * near) - extend) * attention;
        let close = carry.tuck * (1. - extend) * (1. - attention);
        let idle = 0.029 * (1.79 * clock - 1.2 * distal + side * 0.52).sin()
            + 0.018 * (3.04 * clock + side * 1.45 - 0.82 * distal).sin();
        // A small unilateral flex, not the two-arm prey grip.
        let check = carry.look.verify * (0.54 + 0.46 * near) * (0.35 + 0.65 * distal);
        let normal = 0.167 * close - 0.226 * reach + 0.132 * check;
        // Open before accelerating. The tips start curling first, with
        // the near arm a fraction ahead, then the shaft draws inward.
        let open = carry.look.reach;
        let curl = ease((carry.look.grasp - 0.18 * (1. - distal) + 0.032 * near) / 0.80);
        let extended = normal + (-0.22 - normal) * open;
        // Keep the hook closed while flexion moves proximally to
        // press the prey tail-first against the oral cone.
        let bend = 0.29 + 0.24 * draw * (1. - 1.5 * distal);
        let hunting = extended + (bend - extended) * curl;
        let flex = idle * (1. - 0.91 * brace) + hunting + (0.202 - hunting) * carry.look.flinch;
        let b = section(side, i + 2, 0.);
        // The pivot lies ~80% of the way up from the ventral edge.
        let pivot = b.p - b.ventral * (0.6 * b.h);
        // Open the comb a little and lower it across the proximal joints.
        // Keep the shaft seated and preserve the hooked shape of the tip.
        let flex = flex + (-0.20 - flex) * probe;
        let mut hinge = Rotation::about(-b.across, TRAVEL[i] * flex);
        if i < 5 && probe > 0. {
            hinge = Rotation::about(V(0., 0., 1.), -9.8 * probe).compose(hinge);
        }
        if i == 0 {
            // A little abduction at the shaft; no side swing at the tip.
            hinge = Rotation::about(
                -V::UP,
                side * (0.95 + 1.1 * brace + 1.6 * open - 0.8 * curl
                    + 3.4 * draw
                    + 1.15 * reach
                    + 2.65 * close
                    + 1.8 * attention
                    + 0.38 * (1. - brace) * (1.6 * clock).sin()),
            )
            .compose(hinge);
            // Roll the two combs slightly apart as they fold underneath.
            hinge = Rotation::about(V(1., 0., 0.), -side * 5.9 * draw).compose(hinge);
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
pub(in crate::life) fn sample(
    frames: &mut [Pose; 13],
    id: usize,
    time: f32,
    root: &Pose,
    look: Look,
) {
    let carry = Carry::new(id, time, root, look);
    let left = chain(id, time, -1., &carry);
    let right = chain(id, time, 1., &carry);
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

// Apply the same terminal transforms as appendagePose in asase.metal.
pub(in crate::life) fn hooks(frame: &Pose) -> [V; 2] {
    [-1., 1.].map(|side| {
        let (q, offset) = if side > 0. {
            (
                frame.pelvic,
                V(frame.attitude[3], frame.gaze[2], frame.gaze[3]),
            )
        } else {
            (
                frame.breathing,
                V(frame.center[3], frame.gaze[0], frame.gaze[1]),
            )
        };
        Rotation(V(q[0], q[1], q[2]), q[3]).apply(section(side, 14, 1.).p) + offset
    })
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
            for k in 0..1440 {
                let mut parent = (Rotation(V::default(), 1.), V::default());
                let time = k as f32 / 60.;
                let (root, look) = crate::life::attention::sample(0, time);
                let poses = chain(0, time, side, &Carry::new(0, time, &root, look));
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
    fn reach_precedes_departure_and_favours_the_seen_side() {
        let x = |time, side| {
            let (root, look) = crate::life::attention::sample(0, time);
            let (r, d) = chain(0, time, side, &Carry::new(0, time, &root, look))[12];
            (r.apply(section(side, 14, 1.).p) + d).0
        };
        for side in [-1., 1.] {
            assert!(x(0., side) > x(18., side) + 0.015);
            assert!(x(21.3, side) > x(18., side) + 0.01);
        }
        assert!(x(35.7, 1.) > x(35.7, -1.) + 0.004);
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
                0., 1.4, 1.8, 2.25, 2.58, 5.85, 6.2, 8., 12.3, 13.5, 22.8, 24.7, 25.8, 26.2, 26.40,
                26.52, 26.59, 26.70, 26.84, 26.93, 27.0, 27.08, 27.14, 27.2, 35., 35.7, 36.4, 38.,
                46., 401.65, 432.75, 433.35, 478.08, 607.56, 1039.56,
            ] {
                let mut frames = [Pose::default(); 13];
                let (root, mut look) = crate::life::Alarms::default().pose(0, t);
                // Also exercise both sides at the full exploratory excursion.
                if t == 5.85 {
                    look.probe = [1., 1.];
                }
                sample(&mut frames, 0, t, &root, look);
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

    #[test]
    fn posed_teeth_clear_the_road_stone_and_sand() {
        use crate::life::{Alarms, Spine, spine::Head};
        let mut head = Mesh::default();
        let skin = part(0, 4, V::UP);
        let mut touch = Touch::new(crate::street::drift(&mut Mesh::default()));
        cuticle::body(&mut head, 0, skin.tint);
        let alarms = Alarms::default();
        for side in [-1., 1.] {
            let rim = cuticle::socket(&head, 0, side);
            let mut m = Mesh::default();
            appendage::build(&mut m, skin, side, &rim);
            for t in [
                3.5, 5.6, 5.75, 6., 17.45, 17.5, 17.55, 17.60, 18.27, 18.33, 18.5,
            ] {
                let (p, mut look) = alarms.pose(0, t);
                look.probe = touch.response(&alarms, 0, t, &p, look);
                let head = Head::new(&p, &Spine::trunk(0, &p, look));
                let mut frames = [Pose::default(); 13];
                sample(&mut frames, 0, t, &p, look);
                let mut min = f32::INFINITY;
                for v in &m.vertices {
                    let k = head.at(deform(v, &frames).0);
                    let gap = k.1
                        - crate::street::height(k.0, k.2).max(touch.stones.top(k).unwrap_or(-1.));
                    min = min.min(gap);
                }
                assert!(min >= 0., "penetration on side {side} at {t}: {min}");
                if (side > 0. && (t == 5.75 || t == 17.5)) || (side < 0. && t == 18.33) {
                    assert!(min < 0.0006, "missed surface on side {side} at {t}: {min}");
                }
            }
        }
    }
}
