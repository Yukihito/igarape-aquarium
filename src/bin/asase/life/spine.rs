// Daley & Edgecombe (2014), fig. 5: the trunk flaps L1–L13 are
// distinct from the small anterior flaps. Use their insertions as rig
// stations. Joint travel and timing are animation choices, not fossil data.
use super::{COUNT, Pose, SWIMMERS, V, four, velocity};

pub(super) const SEGMENTS: usize = 13;
const FIRST: f32 = 0.101;
const SPAN: f32 = 0.248;
const STEP: f32 = SPAN / (SEGMENTS - 1) as f32;
const ROOT: usize = 5; // segment straddling the tracked centre (x = 0)

pub(super) fn station(i: usize) -> f32 {
    FIRST - STEP * i as f32
}

// The head and the tail fan continue the two end frames rigidly.
// Adjacent frames meet at the hinge; blend only across its soft tissue.
fn binding(x: f32) -> (usize, f32) {
    let u = ((FIRST - x) / STEP).clamp(0., (SEGMENTS - 1) as f32);
    let index = (u as usize).min(SEGMENTS - 2);
    let t = ((u - index as f32 - 0.12) / 0.76).clamp(0., 1.);
    (index, t * t * (3. - 2. * t))
}

pub(super) fn bind(id: usize, x: f32) -> [f32; 2] {
    let (joint, weight) = binding(x);
    [(COUNT + id * SEGMENTS + joint) as f32, weight]
}

fn xyz([x, y, z, _]: [f32; 4]) -> V {
    V(x, y, z)
}

#[repr(transparent)]
#[derive(Default)]
pub(super) struct Spine([Pose; SEGMENTS]);

// Rigid extension of the first trunk segment, including roll (deform()).
pub(super) struct Head {
    origin: V,
    pub(super) forward: V,
    pub(super) up: V,
    pub(super) side: V,
    pub(super) size: f32,
}

impl Head {
    pub(super) fn new(p: &Pose, spine: &Spine) -> Self {
        let [x, y, z, size] = p.center;
        let (head, forward) = spine.axis(0.123);
        let lateral = forward.cross(V::UP).unit();
        let (s, c) = super::gait::Steering::from_pose(p).bank().sin_cos();
        let up = lateral.cross(forward) * c + lateral * s;
        Self {
            origin: V(x, y, z) + (head - forward * 0.123) * size,
            forward,
            up,
            side: forward.cross(up),
            size,
        }
    }

    pub(super) fn at(&self, local: V) -> V {
        self.origin + (self.forward * local.0 + self.up * local.1 + self.side * local.2) * self.size
    }
}

impl Spine {
    pub(super) fn new(index: usize, time: f32, root: &Pose, look: super::attention::Look) -> Self {
        let mut spine = Self::trunk(index, root, look);
        super::appendage::sample(&mut spine.0, index, time, root, look);
        spine
    }

    // A historical wake needs only the axis, never the jaw transforms.
    pub(super) fn trunk(index: usize, root: &Pose, look: super::attention::Look) -> Self {
        let forward = xyz(root.attitude);
        let side = forward.cross(V::UP).unit();
        let flat = V::UP.cross(side);
        // Look along the trajectory ahead of the centre and back along
        // its wake. Limit delay at low speed so a tight turn cannot fold
        // the animal in half. This also works on a seek or paused frame.
        let route = root.attitude[3];
        let delay = root.center[3] / velocity(index, route).len().hypot(0.135);
        let settle = root.gaze[2];

        let launch_pitch = look.launch.pitch();
        let directions: [V; SEGMENTS] = std::array::from_fn(|j| {
            let x = station(j);
            let tangent = velocity(index, route + x * delay);
            let turn = tangent.dot(side).atan2(tangent.dot(flat));
            let trailing = (FIRST - x) / SPAN;
            let power = super::gait::effort(root, trailing, 0.);
            let recoil = 0.052 * power * trailing * (root.breathing[0] - 4.1 * trailing).sin();
            let front = (1. - trailing).powi(2);
            let yaw = look.veer * (1. - 0.68 * trailing)
                + look.yaw * front
                + (1. - 0.85 * settle) * 0.73 * (turn / 0.73).tanh()
                + recoil;
            let slope = tangent.1.atan2(tangent.0.hypot(tangent.2));
            // A climbing head levels out at the shelf while the rear
            // segments are still rising. Leave room for the fan below.
            let elevation = -look.dip * front + 0.78 * slope * (1. - settle) + root.breathing[2];
            // Support the midbody, keeping the mouth, spines and fan
            // clear of the sand. Preserve a little residual fin recoil.
            let lifted =
                0.19 * super::gait::ease(x / 0.096) - 0.08 * super::gait::ease((-x - 0.025) / 0.12);
            let angle = elevation + (lifted - elevation) * look.grounded;
            let (s, c) = (angle + launch_pitch * super::gait::ease(x / 0.05)).sin_cos();
            (flat * yaw.cos() + side * yaw.sin()) * c + V::UP * s
        });

        // Each rigid transform is origin + forward*x in unscaled metres.
        // Solve from the centre towards both ends so the neighbouring
        // transforms give exactly the same point at each hinge.
        let mut origins = [V::default(); SEGMENTS];
        for j in (0..ROOT).rev().chain(ROOT + 1..SEGMENTS) {
            let parent = if j < ROOT { j + 1 } else { j - 1 };
            let hinge = (station(j) + station(parent)) * 0.5;
            origins[j] = origins[parent] + (directions[parent] - directions[j]) * hinge;
        }
        let frames = std::array::from_fn(|j| Pose {
            center: four(origins[j], 0.),
            attitude: four(directions[j], 0.),
            ..Pose::default()
        });
        Self(frames)
    }

    pub(super) fn hooks(&self) -> [V; 2] {
        super::appendage::hooks(&self.0[SEGMENTS - 1])
    }

    // Same blend as Metal, for the surface wake and clearance checks.
    pub(super) fn axis(&self, x: f32) -> (V, V) {
        let (i, t) = binding(x);
        let (a, b) = (&self.0[i], &self.0[i + 1]);
        let along = xyz(a.attitude).lerp(xyz(b.attitude), t);
        (
            xyz(a.center).lerp(xyz(b.center), t) + along * x,
            along.unit(),
        )
    }
}

// The prefix through prey is the Metal pose palette. The foot targets
// follow it in Rust but have their own constant buffer (vertex slot 4).
#[derive(Default)]
#[repr(C)]
pub struct Poses {
    pub animals: [Pose; COUNT],
    pub(super) joints: [Spine; SWIMMERS],
    pub(super) prey: Pose,
    pub feet: crate::abi::Feet,
    pub plates: crate::abi::Plates,
}
pub const POSE_COUNT: usize = COUNT + SEGMENTS * SWIMMERS + 1;
const _: () = assert!(
    std::mem::offset_of!(Poses, feet) == POSE_COUNT * size_of::<Pose>()
        && POSE_COUNT * size_of::<Pose>() <= 4096
);

impl Poses {
    // Same order as the prefix sent to Metal, without reinterpreting bytes.
    pub(crate) fn palette(&self) -> impl Iterator<Item = &Pose> {
        self.animals
            .iter()
            .chain(self.joints.iter().flat_map(|s| &s.0))
            .chain([&self.prey])
    }

    // World-space samples along the visible body, with the same bend
    // and scale used by the renderer. A crawler's origin is at its feet.
    pub(crate) fn sight_points(&self, id: usize) -> [V; 3] {
        let pose = self.animals[id];
        let origin = xyz(pose.center);
        let size = pose.center[3];
        if id < SWIMMERS {
            [0., 0.125, -0.15].map(|x| origin + self.joints[id].axis(x).0 * size)
        } else {
            let back = origin + xyz(pose.pelvic) * (0.011 * size);
            let axis = xyz(pose.attitude) * (0.027 * size);
            [back, back + axis, back - axis]
        }
    }

    // Sample the live, bent underside. The receiver supplies its own
    // height, including the lip of the hollow and individual stones.
    #[allow(dead_code)] // The specimen viewer has no floor.
    pub fn shadows(&self) -> [crate::abi::SwimmerShadow; SWIMMERS] {
        std::array::from_fn(|i| {
            let center = self.animals[i].center;
            let bank = super::gait::Steering::from_pose(&self.animals[i]).bank();
            let belly = [0.121, 0.063, 0., -0.065, -0.138].map(|x| {
                let (p, axis) = self.joints[i].axis(x);
                let side = axis.cross(V::UP).unit();
                let down = axis.cross(side) * bank.cos() - side * bank.sin();
                let V(radius, _, depth) = super::cuticle::section(x);
                four(
                    xyz(center) + (p + down * depth) * center[3],
                    radius * center[3],
                )
            });
            crate::abi::SwimmerShadow { center, belly }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;
    use crate::life::{cuticle, geometry, swimmer};

    // Locate the same bends in the route regardless of the swimming pace.
    fn at_route(route: f32) -> Spine {
        let (mut lo, mut hi) = (0., 2. * route + 10.);
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if swimmer(0, mid).attitude[3] < route {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Spine::new(0, hi, &swimmer(0, hi), Default::default())
    }

    #[test]
    fn contact_follows_the_underside_through_settling_and_liftoff() {
        let mut poses = Poses::default();
        let mut clearance = |time| {
            crate::life::sample(&mut poses, time);
            let shadows = poses.shadows();
            for (body, root) in shadows.iter().zip(poses.animals) {
                assert_eq!(body.center, root.center);
                let size = root.center[3];
                assert!((body.belly[2][3] - cuticle::section(0.).0 * size).abs() < 1e-6);
                assert!(body.belly[4][3] < body.belly[2][3] * 0.5);
                for [x, y, z, w] in body.belly {
                    assert!(x.is_finite() && y.is_finite() && z.is_finite() && w > 0.);
                }
            }
            shadows[0]
                .belly
                .map(|[x, y, z, _]| y - crate::street::height(x, z))
        };
        assert!(clearance(12.)[2] > 0.05);
        let resting = clearance(18.5);
        assert!((0.0..0.01).contains(&resting[2]));
        assert!(resting[4] > resting[2] + 0.01);
        let rising = clearance(19.5);
        assert!(rising[0] > resting[0] && rising[2] > resting[2]);
        assert!(clearance(21.5)[2] > rising[2] + 0.01);
    }

    #[test]
    fn bindings_stay_inside_each_swimmers_own_palette() {
        let mut mesh = Mesh::default();
        geometry(&mut mesh);
        for v in mesh.vertices {
            let id = v.animal as usize;
            if v.material == 36. {
                assert!(id < SWIMMERS);
                assert_eq!(v.motion, (POSE_COUNT - 1) as f32);
            }
            if id >= SWIMMERS {
                let [plate, blend] = v.jaw_gill;
                assert_eq!(plate.fract(), 0.);
                assert!((0.0..1.).contains(&blend));
                assert!((0.0..=(crate::abi::PLATE_COUNT - 1) as f32).contains(&(plate + blend)));
                continue;
            }
            let [j, blend] = v.jaw_gill;
            let base = COUNT + id * SEGMENTS;
            assert_eq!(j.fract(), 0.);
            assert!((base..base + SEGMENTS - 1).contains(&(j as usize)));
            assert!((0.0..=1.).contains(&blend));
            if v.p.0 >= 0.12 {
                assert_eq!([j, blend], [base as f32, 0.]);
            }
        }
    }

    #[test]
    fn articulated_trunk_keeps_its_length_and_does_not_kink() {
        let min_alignment = 13.0f32.to_radians().cos();
        for id in 0..SWIMMERS {
            for step in 0..1200 {
                let t = step as f32 * 0.1;
                let (root, look) = crate::life::attention::sample(id, t);
                let spine = Spine::new(id, t, &root, look);
                assert!(spine.axis(0.).0.len() < 1e-6);
                let mut length = 0.;
                for j in 1..SEGMENTS {
                    let (a, u) = spine.axis(station(j - 1));
                    let (b, v) = spine.axis(station(j));
                    assert!(u.dot(v) > min_alignment, "swimmer {id}, t={t}, joint {j}");
                    length += (a - b).len();
                }
                assert!((length - SPAN).abs() < 0.001);
            }
        }
    }

    #[test]
    fn head_leads_into_the_turn_dive_and_climb() {
        let directions = |t| {
            let spine = at_route(t);
            (spine.axis(0.12).1, spine.axis(-0.19).1)
        };
        let (head, tail) = directions(4.4);
        assert!(head.cross(tail).1 > 0.5);
        let (head, tail) = directions(10.15);
        assert!(head.1 < tail.1 - 0.05);
        let (head, tail) = directions(89.24);
        assert!(head.1 > tail.1 + 0.05);
        let (head, tail) = directions(90.18);
        assert!(head.1 < tail.1 - 0.05);
    }
}
