use super::{
    Mesh, V, four,
    mesh::Skin,
    street::{HOLLOWS, Hollow, height},
};
use crate::scene::Material as Mat;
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
mod olenoides;
pub(crate) use olenoides::limb_plate;
pub use olenoides::{Mount, mounted};
mod packing;
mod passage;
mod pikaia;
mod rest;
mod sediment;
mod spine;
mod tail;
mod wake;
pub use alarm::{Alarms, step_radius};
use gait::swimmer;
pub use gait::{Steering, Swimmer};
pub use packing::{POSE_COUNT, PREY_SLOT};
pub use sediment::Sediment;
pub(crate) use spine::SEGMENTS;
use spine::Spine;
pub use wake::WakeHistory;

// The phase is continuous across the lip. A longer beat occasionally
// carries one turn out of the hollow and along the submerged pavement.
fn swim_offset(pool: Hollow, t: f32, i: f32) -> V {
    let phase = t * gait::route_rate(i) + i * 4.53 + 0.25;
    let a = phase + 0.092 * (phase * 2.19).sin() - 0.051 * (phase * 3.38).sin();
    let excursion = (0.5 + 0.5 * ((a - PI * 0.5) / 2.).cos()).powi(6);
    let u = (0.51 + 0.054 * (phase * 2.72).sin()) * a.cos();
    let v = (0.51 + 0.047 * (phase * 1.88).cos()) * a.sin();
    let x = pool.width * u;
    let z = pool.length * v + pool.shelf * excursion * (0.74 + 0.043 * (0.72 * phase).sin());
    // Start climbing while still over sand. The broad smooth envelope
    // ignores individual stones and allows room for the head and tail.
    let r = (u * u + (z / pool.length).powi(2)).sqrt();
    let ascent = ((r - 0.43) / 0.41).clamp(0., 1.);
    let dive = 1. - ascent * ascent * (3. - 2. * ascent);
    let depth = 0.043
        + 0.003 * (phase * 3.1).sin()
        + dive * (0.091 + 0.018 * i + 0.016 * (phase * 1.62).sin());
    V(x, -depth, z)
}

fn swim(pool: Hollow, t: f32, i: f32) -> V {
    V(pool.x, 0., pool.z) + swim_offset(pool, t, i)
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
    // Difference the short chord before adding the world origin. In a slow
    // turn, rounding either endpoint in world space can change the heading.
    let at = |s| swim_offset(HOLLOWS[index], s, index as f32);
    (at(t + 0.15) - at(t - 0.15)) / 0.3
}

// Ground-plane motion shared by the visible crawler and its observer.
fn crawler_path(i: usize, t: f32) -> (V, f32) {
    let a = t * 0.146 + i as f32 * 2.47;
    let theta = a + 0.34 * (2.9 * a).sin();
    (crawler_at(i, theta), theta)
}
const TRACK_X: f32 = 0.077;
const TRACK_Z: f32 = 0.069;
pub fn crawler_center(i: usize) -> V {
    let (r, u, v) = CRAWLERS[i];
    let pool = HOLLOWS[r];
    V(pool.x + u, 0., pool.z + v)
}
fn crawler_at(i: usize, theta: f32) -> V {
    let (s, c) = theta.sin_cos();
    crawler_center(i) + V(TRACK_X * c, 0., TRACK_Z * s)
}

/// World-space root shared by camera tracking, culling and observations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub center: V,
    pub forward: V,
    pub size: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Crawler {
    pub center: V,
    pub forward: V,
    pub up: V,
    pub size: f32,
    pub curl: f32,
    pub stride: f32,
    pub time: f32,
    pub probe: f32,
    pub mount_height: f32,
}

/// A visible Pikaia. At the instant of capture progress is Some(0),
/// distinct from a freely swimming individual.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pikaia {
    pub center: V,
    pub forward: V,
    pub feeding: Option<f32>,
}

#[derive(Default)]
pub struct Poses {
    pub swimmers: [Swimmer; SWIMMERS],
    pub crawlers: [Crawler; CRAWLERS.len()],
    /// One encounter per swimmer. None before appearance and after ingestion.
    pub pikaia: [Option<Pikaia>; SWIMMERS],
    launches: [rest::Launch; SWIMMERS],
    joints: [Spine; SWIMMERS],
    pub feet: crate::abi::Feet,
    pub plates: crate::abi::Plates,
}

impl Poses {
    /// Follow IDs enumerate swimmers then crawlers, independent of the GPU rig.
    pub fn body(&self, id: usize) -> Body {
        if id < SWIMMERS {
            let s = self.swimmers[id];
            Body {
                center: s.center,
                forward: s.forward,
                size: s.size,
            }
        } else {
            let c = self.crawlers[id - SWIMMERS];
            Body {
                center: c.center,
                forward: c.forward,
                size: c.size,
            }
        }
    }
}

#[cfg(test)]
pub fn sample(state: &mut Poses, t: f32) {
    Alarms::default().sample(state, t);
}

impl Alarms {
    pub fn sample(&self, state: &mut Poses, t: f32) {
        self.sample_on_bed(state, t, None);
    }

    pub fn sample_on_bed(&self, state: &mut Poses, t: f32, mut touch: Option<&mut Touch>) {
        for index in 0..SWIMMERS {
            let (root, mut look) = self.pose(index, t);
            if let Some(bed) = touch.as_deref_mut() {
                look.probe = bed.response(self, index, t, &root, look);
            }
            let spine = Spine::new(index, self.clock(index, t), &root, look);
            state.pikaia[index] = look.prey.pose(&root, &spine);
            state.joints[index] = spine;
            state.swimmers[index] = root;
            state.launches[index] = look.launch;
        }
        for i in 0..CRAWLERS.len() {
            olenoides::place(
                state,
                i,
                t,
                touch.as_ref().map(|bed| &bed.crawl[i]),
                &self.crawlers[i],
            );
        }
    }
}
fn part(id: usize, mat: Mat, tint: V) -> Skin {
    Skin {
        animal: id as i16,
        mat: mat as u8,
        tint,
    }
}
fn radiodont(m: &mut Mesh, id: usize) {
    let shell = part(id, Mat::Appendage, V(0.555, 0.49, 0.37));
    let head = m.vertices.len();
    cuticle::body(m, id, shell.tint);
    carapace::build(m, id, shell.tint);
    for s in [-1., 1.] {
        eyes::build(m, id, s);
        let socket = cuticle::socket(m, head, s);
        appendage::build(m, shell, s, &socket);
    }
}
pub fn geometry(m: &mut Mesh) -> usize {
    build_geometry(m, SWIMMERS, COUNT - SWIMMERS, false)
}

pub fn specimen(m: &mut Mesh) -> usize {
    build_geometry(m, 1, 1, true)
}

fn build_geometry(m: &mut Mesh, swimmers: usize, crawlers: usize, exhibit: bool) -> usize {
    for id in 0..swimmers {
        let start = m.vertices.len();
        radiodont(m, id);
        tail::base(m, id);
        for v in &mut m.vertices[start..] {
            v.jaw_gill = spine::bind(id, v.p.0);
            // Oral vertices follow the same transfer as the captured animal.
            if v.material == Mat::Mouth.raw() {
                v.motion = PREY_SLOT as f32;
            }
        }
    }
    for id in 0..swimmers {
        lobes::muscles(m, id);
    }
    for id in SWIMMERS..SWIMMERS + crawlers {
        olenoides::build(m, id, exhibit);
    }
    for id in 0..swimmers {
        pikaia::organs(m, id);
    }
    if exhibit {
        crate::street::crossing_chip(m);
    }
    let opaque = m.indices.len();
    for id in 0..swimmers {
        lobes::membranes(m, id);
        tail::blades(m, id);
        pikaia::tissue(m, id);
    }
    opaque
}

fn margins(p: &Swimmer, spine: &Spine) -> (f32, f32) {
    let V(x, y, z) = p.center;
    let size = p.size;
    let (mut floor, mut top) = (1f32, 1f32);
    // Include the curved tips of the appendages, the tail fan
    // and the stroke envelope on both sides of the trunk.
    let roll = p.steering.bank();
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
    fn patrol_velocity_matches_the_same_path_at_the_origin() {
        for (index, mut pool) in HOLLOWS.into_iter().enumerate() {
            pool.x = 0.;
            pool.z = 0.;
            let at = |s| swim(pool, s, index as f32);
            for t in [3.6, 6.0833335, 18.25] {
                assert_eq!(velocity(index, t), (at(t + 0.15) - at(t - 0.15)) / 0.3);
            }
        }
    }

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
            for id in 0..COUNT {
                let V(x, y, z) = poses.body(id).center;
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
                let f = poses.swimmers[id].forward;
                if step > 0 {
                    peak[id] = peak[id].max((f - last[id]).len() * 20.);
                }
                last[id] = f;
                let (floor, surface) = margins(&poses.swimmers[id], &poses.joints[id]);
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
