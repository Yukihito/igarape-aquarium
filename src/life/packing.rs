//! Conversion to the existing AquaPose layout. No simulation inputs are
//! overwritten when the trunk has finished consuming pitch and settling.
use super::{
    COUNT, Crawler, Pikaia, Poses, SWIMMERS, Swimmer, four,
    rest::Launch,
    spine::{Joint, SEGMENTS},
};
use crate::abi::Pose;

pub const PREY_SLOT: usize = COUNT + SEGMENTS * SWIMMERS;
pub const POSE_COUNT: usize = PREY_SLOT + 1;

impl Poses {
    /// Only this boundary assigns GPU addresses to the sampled poses.
    pub fn palette(&self) -> impl Iterator<Item = Pose> {
        self.swimmers
            .iter()
            .zip(&self.launches)
            .map(|(&root, &launch)| root.pack(launch))
            .chain(self.crawlers.iter().copied().map(Crawler::pack))
            .chain(
                self.joints
                    .iter()
                    .flat_map(|s| s.0.iter().copied().map(Joint::pack)),
            )
            .chain([pack_prey(self.pikaia)])
    }
}

impl Crawler {
    fn pack(self) -> Pose {
        Pose {
            center: four(self.center, self.size),
            attitude: four(self.forward, self.curl),
            pelvic: four(self.up, self.mount_height),
            breathing: [self.stride, self.time, self.probe, 1.],
            ..Pose::default()
        }
    }
}

impl Swimmer {
    fn pack(self, launch: Launch) -> Pose {
        Pose {
            center: four(self.center, self.size),
            attitude: four(self.forward, self.route),
            breathing: [self.phase, self.speed, launch.age, self.trim],
            pelvic: self.power,
            gaze: [
                self.span,
                self.steering.now,
                launch.weight,
                self.steering.ahead,
            ],
        }
    }
}

// A trunk joint and the matching pair of appendage segments share 80 bytes.
// The two translations occupy the unused w lanes and the last four floats.
impl Joint {
    pub(super) fn pack(self) -> Pose {
        let [(left, a), (right, b)] = self.arms;
        Pose {
            center: four(self.origin, a.0),
            attitude: four(self.forward, b.0),
            breathing: four(left.0, left.1),
            pelvic: four(right.0, right.1),
            gaze: [a.1, a.2, b.1, b.2],
        }
    }
}

// Pikaia and the oral tissue address prey by swimmer ID. One fixed
// array per lane means no fallback slot and no repeated writes for an ID.
fn pack_prey(prey: [Option<Pikaia>; SWIMMERS]) -> Pose {
    let mut out = Pose::default();
    let slots = [&mut out.center, &mut out.attitude, &mut out.breathing];
    for (id, animal) in prey.into_iter().enumerate() {
        let Some(p) = animal else {
            slots[id][3] = -1.;
            continue;
        };
        *slots[id] = four(p.center, p.feeding.unwrap_or(0.));
        let dir = p.forward;
        out.pelvic[id] = dir.2.atan2(dir.0);
        out.gaze[id] = dir.1.atan2(dir.0.hypot(dir.2));
    }
    out
}
const fn check_layout(swimmers: usize, poses: usize, feet_bytes: usize) {
    assert!(
        swimmers == 3,
        "prey slots: exactly three distinct swimmer IDs fit center/attitude/breathing"
    );
    assert!(
        poses <= 4096 / size_of::<Pose>(),
        "AquaPose palette exceeds the 4096-byte Metal limit"
    );
    assert!(
        feet_bytes <= 4096,
        "AquaFeet exceeds the 4096-byte Metal limit"
    );
    assert!(
        poses == crate::abi::SHORE_POSES,
        "palette length differs from AquaModelDraw.poses"
    );
}
const _: () = check_layout(SWIMMERS, POSE_COUNT, size_of::<crate::abi::Feet>());

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{V, appendage::Rotation, gait::Steering, sample};

    fn xyz([x, y, z, _]: [f32; 4]) -> V {
        V(x, y, z)
    }

    #[test]
    fn root_keeps_cpu_inputs_and_only_sends_launch_after_the_bend() {
        let root = Swimmer {
            center: V(1., 2., 3.),
            size: 4.,
            forward: V(5., 6., 7.),
            route: 8.,
            phase: 9.,
            speed: 10.,
            pitch: -1.,
            trim: 12.,
            power: [13., 14., 15., 16.],
            span: 17.,
            steering: Steering {
                now: 18.,
                ahead: 20.,
            },
            settle: -2.,
        };
        let p = root.pack(Launch {
            age: 11.,
            weight: 19.,
        });
        assert_eq!(
            [p.center, p.attitude, p.breathing, p.pelvic, p.gaze],
            std::array::from_fn(|r| std::array::from_fn(|c| (4 * r + c + 1) as f32))
        );
        assert_eq!((root.pitch, root.settle), (-1., -2.));
    }

    #[test]
    fn each_swimmer_recovers_its_own_spine_and_both_hooks() {
        let mut state = Poses::default();
        sample(&mut state, 26.75);
        let palette: Vec<_> = state.palette().collect();
        assert_eq!(palette.len(), POSE_COUNT);
        for (id, root) in state.swimmers.iter().enumerate() {
            assert_eq!(xyz(palette[id].center), root.center);
            let mut spine = super::super::Spine::default();
            for j in 0..SEGMENTS {
                let p = palette[COUNT + id * SEGMENTS + j];
                let [ay, az, by, bz] = p.gaze;
                let rot = |q: [f32; 4]| Rotation(xyz(q), q[3]);
                spine.0[j] = Joint {
                    origin: xyz(p.center),
                    forward: xyz(p.attitude),
                    arms: [
                        (rot(p.breathing), V(p.center[3], ay, az)),
                        (rot(p.pelvic), V(p.attitude[3], by, bz)),
                    ],
                };
            }
            assert_eq!(spine.0, state.joints[id].0, "swimmer {id}");
            assert_eq!(spine.hooks(), state.joints[id].hooks());
        }
        assert!(palette[PREY_SLOT] == pack_prey(state.pikaia));
    }

    #[test]
    fn three_simultaneous_prey_keep_distinct_positions_progress_and_headings() {
        let prey = [
            (V(1., 2., 3.), V(-1., 0.6, 1.).unit(), 0.2),
            (V(4., 5., 6.), V(1., -0.5, 2.).unit(), 0.7),
            (V(7., 8., 9.), V(1., 0.2, -1.).unit(), 1.4),
        ];
        let p = pack_prey(prey.map(|(center, forward, feed)| {
            Some(Pikaia {
                center,
                forward,
                feeding: Some(feed),
            })
        }));
        for (id, (center, dir, feed)) in prey.into_iter().enumerate() {
            let slot = [p.center, p.attitude, p.breathing][id];
            assert_eq!(
                slot,
                four(center, feed),
                "prey slot {id} overwritten or aliased"
            );
            let (s, c) = p.pelvic[id].sin_cos();
            let (u, v) = p.gaze[id].sin_cos();
            assert!((V(c * v, u, s * v) - dir).len() < 1e-6, "prey heading {id}");
        }
    }

    #[test]
    fn hidden_and_free_swimmers_keep_the_shader_conventions() {
        let free = Pikaia {
            center: V(1., 2., 3.),
            forward: V(0., 0., 1.),
            feeding: None,
        };
        let p = pack_prey([None, Some(free), None]);
        assert_eq!(p.center, [0., 0., 0., -1.]);
        assert_eq!(p.attitude, [1., 2., 3., 0.]);
        assert_eq!(p.breathing, [0., 0., 0., -1.]);
        assert_eq!(p.pelvic, [0., std::f32::consts::FRAC_PI_2, 0., 0.]);
        assert_eq!(p.gaze, [0.; 4]);
    }

    #[test]
    fn crawler_mount_uses_the_same_root_as_the_camera() {
        use crate::life::{Mount, mounted};
        let mut state = Poses::default();
        mounted(&mut state, 1.2, Mount::Crossing);
        let root = state.body(SWIMMERS);
        let c = state.crawlers[0];
        let p = state.palette().nth(SWIMMERS).unwrap();
        assert_eq!(p.center, four(root.center, root.size));
        assert_eq!(p.attitude, four(root.forward, c.curl));
        assert_eq!(p.pelvic, four(c.up, c.mount_height));
        assert_eq!(p.breathing, [c.stride, c.time, c.probe, 1.]);
    }

    #[test]
    fn current_transfer_sizes() {
        assert_eq!(POSE_COUNT * size_of::<Pose>(), 4080);
        assert_eq!(size_of::<crate::abi::Feet>(), 4096);
    }
    #[test]
    #[should_panic(expected = "prey slots")]
    fn no_fourth_prey_can_reuse_the_third_slot() {
        check_layout(4, 51, 4096);
    }
    #[test]
    #[should_panic(expected = "AquaPose palette exceeds")]
    fn reject_extra_pose() {
        check_layout(3, 52, 4096);
    }
    #[test]
    #[should_panic(expected = "AquaFeet exceeds")]
    fn reject_extra_foot() {
        check_layout(3, 51, 4112);
    }
}
