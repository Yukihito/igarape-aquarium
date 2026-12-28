use super::{
    Mesh, Pose, V, four,
    mesh::Skin,
    street::{HOLLOWS, Hollow, height, rod},
};
use std::f32::consts::{PI, TAU};

mod alarm;
mod appendage;
pub use appendage::Touch;
mod attention;
mod carapace;
mod cuticle;
mod eyes;
mod gait;
mod hunt;
mod lobes;
mod pikaia;
mod rest;
mod sediment;
mod spine;
mod tail;
mod wake;
pub use alarm::{Alarms, step_radius};
use gait::swimmer;
pub use sediment::Sediment;
pub use spine::{POSE_COUNT, Poses};
use spine::{SEGMENTS, Spine};
pub use wake::WakeHistory;

// The phase is continuous across the lip. A longer beat occasionally
// carries one turn out of the hollow and along the submerged pavement.
fn swim(pool: Hollow, t: f32, i: f32) -> V {
    let phase = t * gait::route_rate(i) + i * 4.53 + 0.25;
    let a = phase + 0.092 * (phase * 2.19).sin() - 0.051 * (phase * 3.38).sin();
    let excursion = (0.5 + 0.5 * ((a - PI * 0.5) / 2.).cos()).powi(6);
    let u = (0.51 + 0.054 * (phase * 2.72).sin()) * a.cos();
    let v = (0.51 + 0.047 * (phase * 1.88).cos()) * a.sin();
    let x = pool.x + pool.width * u;
    let z =
        pool.z + pool.length * v + pool.shelf * excursion * (0.74 + 0.043 * (0.72 * phase).sin());
    // Start climbing while still over sand. The broad smooth envelope
    // ignores individual stones and allows room for the head and tail.
    let r = (u * u + ((z - pool.z) / pool.length).powi(2)).sqrt();
    let ascent = ((r - 0.43) / 0.41).clamp(0., 1.);
    let dive = 1. - ascent * ascent * (3. - 2. * ascent);
    let depth = 0.043
        + 0.003 * (phase * 3.1).sin()
        + dive * (0.091 + 0.018 * i + 0.016 * (phase * 1.62).sin());
    V(x, -depth, z)
}

pub const SWIMMERS: usize = HOLLOWS.len();
// Positions relative to the hollow centre, on level sand or on the shelf.
const CRAWLERS: [(usize, f32, f32); 8] = [
    (0, 0.04, 1.03),
    (0, 0.20, 0.85),
    (0, -0.1, -0.19),
    (1, 0.27, -0.29),
    (1, -0.25, 0.18),
    (2, 0.38, 0.29),
    (2, -0.34, 0.16),
    (2, -0.12, -0.46),
];
pub const COUNT: usize = SWIMMERS + CRAWLERS.len();

fn velocity(index: usize, t: f32) -> V {
    let at = |s| swim(HOLLOWS[index], s, index as f32);
    (at(t + 0.15) - at(t - 0.15)) / 0.3
}

// Ground-plane motion shared by the visible crawler and its observer.
fn crawler_path(i: usize, t: f32) -> (V, f32) {
    let (r, u, v) = CRAWLERS[i];
    let pool = HOLLOWS[r];
    let a = t * 0.146 + i as f32 * 2.47;
    let theta = a + 0.34 * (2.9 * a).sin();
    let (s, c) = theta.sin_cos();
    (V(pool.x + u + 0.077 * c, 0., pool.z + v + 0.069 * s), theta)
}

fn stride(theta: f32) -> f32 {
    theta * 49.
}

#[allow(dead_code)]
pub fn specimen_stride(t: f32) -> f32 {
    stride(crawler_path(0, t).1)
}

#[cfg(test)]
pub fn sample(state: &mut Poses, t: f32) {
    Alarms::default().sample(state, t);
}

impl Alarms {
    #[allow(dead_code)] // The specimen viewer has no substrate.
    pub fn sample(&self, state: &mut Poses, t: f32) {
        self.sample_on_bed(state, t, None);
    }

    pub fn sample_on_bed(&self, state: &mut Poses, t: f32, mut touch: Option<&mut Touch>) {
        let poses = &mut state.animals;
        for (index, pose) in poses[..SWIMMERS].iter_mut().enumerate() {
            let (root, mut look) = self.pose(index, t);
            if let Some(bed) = touch.as_deref_mut() {
                look.probe = bed.response(self, index, t, &root, look);
            }
            *pose = root;
            state.joints[index] = Spine::new(index, self.clock(index, t), pose, look);
            look.prey
                .pack(index, pose, &state.joints[index], &mut state.prey);
            // Pitch and settling have already been baked into the spine.
            // Reuse those two lanes for the launch in Metal, leaving the
            // unwrapped swimming clock intact for wake reconstruction.
            pose.breathing[2] = look.launch.age;
            pose.gaze[2] = look.launch.weight;
        }
        for i in 0..CRAWLERS.len() {
            let (V(x, _, z), theta) = crawler_path(i, t);
            let (s, c) = theta.sin_cos();
            let n = V(
                height(x - 0.01, z) - height(x + 0.01, z),
                0.02,
                height(x, z - 0.01) - height(x, z + 0.01),
            )
            .unit();
            poses[SWIMMERS + i] = Pose {
                center: four(V(x, height(x, z) + 0.002, z), 1. - (i % 3) as f32 * 0.12),
                attitude: four(V(-s, 0., c), 0.),
                pelvic: four(n, 0.),
                breathing: [stride(theta), 0., i as f32, 1.],
                ..Pose::default()
            };
        }
    }
}
fn part(id: usize, mat: u8, tint: V) -> Skin {
    Skin {
        animal: id as i16,
        mat,
        tint,
    }
}
fn radiodont(m: &mut Mesh, id: usize) {
    let shell = part(id, 4, V(0.555, 0.49, 0.37));
    let head = m.vertices.len();
    cuticle::body(m, id, shell.tint);
    carapace::build(m, id, shell.tint);
    for s in [-1., 1.] {
        eyes::build(m, id, s);
        let socket = cuticle::socket(m, head, s);
        appendage::build(m, shell, s, &socket);
    }
}
fn trilobite(m: &mut Mesh, id: usize) {
    let shell = part(id, 6, V(0.355, 0.326, 0.285));
    let axial = part(id, 6, V(0.44, 0.395, 0.33));
    m.ellipsoid(V(0., 0.004, 0.), V(0.041, 0.004, 0.022), shell, 24);
    m.ellipsoid(V(0.025, 0.006, 0.), V(0.018, 0.01, 0.024), shell, 24);
    for side in [-1., 1.] {
        m.ellipsoid(
            V(0.029, 0.014, side * 0.009),
            V(0.0029, 0.002, 0.002),
            part(id, 5, V(0.09, 0.08, 0.08)),
            10,
        );
        rod(
            m,
            shell,
            V(0.022, 0.007, side * 0.02),
            V(0.003, 0.004, side * 0.026),
            0.004,
            0.0001,
            8,
        );
        rod(
            m,
            shell,
            V(0.038, 0.005, side * 0.005),
            V(0.062, 0.003, side * 0.019),
            0.0006,
            0.0001,
            6,
        );
    }
    for j in 0..12 {
        let f = j as f32 / 11.;
        let x = 0.015 - 0.053 * f;
        let scale = (1. - 0.91 * f * f).sqrt();
        m.ellipsoid(
            V(x, 0.008 * scale, 0.),
            V(0.0038, 0.009 * scale, 0.0075 * scale),
            axial,
            16,
        );
        for s in [-1., 1.] {
            m.patch(12, 9, |u, v| {
                let (a, b) = (TAU * u).sin_cos();
                let p = V(
                    x - 0.008 * v * v + 0.003 * a,
                    (0.01 - 0.006 * v * v + 0.003 * b) * scale,
                    s * (0.004 + 0.019 * v) * scale,
                );
                shell.v(p, V(a, b, s * v * 0.56).unit(), u, v, 0.)
            });
            let joint = V(x, 0.004, s * 0.014 * scale);
            let end = V(x - 0.012, 0., s * 0.026 * scale);
            rod(m, part(id, 8, shell.tint), joint, end, 0.0012, 0.00023, 5);
        }
    }
}
pub fn geometry(m: &mut Mesh) -> usize {
    build_geometry(m, SWIMMERS, COUNT - SWIMMERS)
}

#[allow(dead_code)]
pub fn specimen(m: &mut Mesh) -> usize {
    build_geometry(m, 1, 1)
}

fn build_geometry(m: &mut Mesh, swimmers: usize, crawlers: usize) -> usize {
    for id in 0..swimmers {
        let start = m.vertices.len();
        radiodont(m, id);
        tail::base(m, id);
        for v in &mut m.vertices[start..] {
            v.jaw_gill = spine::bind(id, v.p.0);
            // Oral vertices follow the same transfer as the captured animal.
            if v.material == 36. {
                v.motion = (POSE_COUNT - 1) as f32;
            }
        }
    }
    for id in 0..swimmers {
        lobes::muscles(m, id);
    }
    for id in SWIMMERS..SWIMMERS + crawlers {
        trilobite(m, id);
    }
    for id in 0..swimmers {
        pikaia::organs(m, id);
    }
    let opaque = m.indices.len();
    for id in 0..swimmers {
        lobes::membranes(m, id);
        tail::blades(m, id);
        pikaia::tissue(m, id);
    }
    opaque
}

fn margins(p: &Pose, spine: &Spine) -> (f32, f32) {
    let [x, y, z, size] = p.center;
    let (mut floor, mut top) = (1f32, 1f32);
    // Include the curved tips of the appendages, the tail fan
    // and the stroke envelope on both sides of the trunk.
    let roll = gait::Steering::from_pose(p).bank();
    // A parked lobe has no 28 mm downstroke. Bound its actual sweep
    // from the travelling power envelope and test the belly separately.
    let sweep = |side| {
        let power = [0.30, 0.40, 0.50]
            .map(|u| gait::effort(p, u, side))
            .into_iter()
            .fold(0.0_f32, f32::max);
        (0.009 + 0.025 * power).min(0.028)
    };
    for (u, v, below, above) in [
        (0.182, 0., 0.035, 0.),
        (0.216, 0.04, 0.025, 0.006),
        (0.216, -0.04, 0.025, 0.006),
        (0.132, 0.045, 0.024, 0.025),
        (0.132, -0.045, 0.024, 0.025),
        (-0.22, 0., 0.007, 0.022),
        (-0.206, 0.049, 0.003, 0.024),
        (-0.206, -0.049, 0.003, 0.024),
        (0.10, 0., 0.026, 0.026),
        (0.04, 0., 0.021, 0.022),
        (0., 0., 0.021, 0.022),
        (-0.042, 0., 0.0195, 0.020),
        (0., 0.095, sweep(1.), 0.029),
        (0., -0.095, sweep(-1.), 0.029),
    ] {
        let (point, axis) = spine.axis(u);
        let side = axis.cross(V::UP).unit();
        let rolled = side * roll.cos() - side.cross(axis) * roll.sin();
        let q = V(x, y, z) + (point + rolled * v) * size;
        floor = floor.min(q.1 - height(q.0, q.2) - below * size);
        top = top.min(-q.1 - above * size);
    }
    (floor, top)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_the_lip_safely_and_return_to_sand() {
        let mut poses = Poses::default();
        let mut deep = [0usize; SWIMMERS];
        let mut shallow = [0usize; SWIMMERS];
        let mut last = [V::default(); SWIMMERS];
        let mut on_shelf = [false; SWIMMERS];
        let mut returns = [0; SWIMMERS];
        let mut peak = [0f32; SWIMMERS];
        let mut clearance = [1f32; SWIMMERS];
        let mut top = [1f32; SWIMMERS];
        const STEPS: usize = 12000;
        for step in 0..STEPS {
            let t = step as f32 * 0.05;
            sample(&mut poses, t);
            for (id, p) in poses.animals.iter().enumerate() {
                let [x, y, z, _] = p.center;
                assert!(y < 0.);
                if id >= SWIMMERS {
                    continue;
                }
                let floor = height(x, z);
                if floor < -0.18 && y < -0.08 {
                    deep[id] += 1;
                    returns[id] += usize::from(on_shelf[id]);
                    on_shelf[id] = false;
                } else if floor > -0.13 && y > -0.055 {
                    shallow[id] += 1;
                    on_shelf[id] = true;
                }
                let [a, b, c, _] = p.attitude;
                let f = V(a, b, c);
                if step > 0 {
                    peak[id] = peak[id].max((f - last[id]).len() * 20.);
                }
                last[id] = f;
                let (floor, surface) = margins(p, &poses.joints[id]);
                clearance[id] = clearance[id].min(floor);
                top[id] = top[id].min(surface);
            }
        }

        for id in 0..SWIMMERS {
            assert!(
                returns[id] >= 6,
                "swimmer {id} stopped visiting the shallows"
            );
            assert!(deep[id] > STEPS / 2);
            assert!((STEPS / 12..STEPS / 3).contains(&shallow[id]));
            assert!(
                clearance[id] > 0. && top[id] > 0.,
                "swimmer {id}, floor {clearance:?}, water {top:?}"
            );
            assert!(peak[id] < 2.6);
        }
    }
}
