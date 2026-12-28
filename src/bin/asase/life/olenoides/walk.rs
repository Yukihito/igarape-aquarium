//! Contact is evaluated in world space at the middle of each stance.
//! The animal moves over planted tips, even on the inside of a turn.
use super::{
    Pose, TAU, V, ease, four,
    limbs::{PAIRS, limb},
};
use crate::{
    life::{Poses, SWIMMERS, TRACK_X, TRACK_Z, crawler_at, crawler_center, crawler_path},
    street::{Stones, height},
};

const N: usize = 105;
const MID: f32 = (N / 2) as f32;
const CELL: f32 = 0.003;

#[derive(Default)]
pub(in crate::life) struct Bed {
    center: V,
    samples: Vec<f32>,
    substrate: Vec<f32>,
    peaks: Vec<V>,
}
impl Bed {
    // Only a small, fixed patch under each foraging route needs sampling.
    // Keep the stone crests separate for smooth anticipation of an obstacle.
    pub(in crate::life) fn new(i: usize, stones: &Stones) -> Self {
        let center = crawler_center(i);
        let mut b = Self {
            center,
            ..Self::default()
        };
        for j in 0..N {
            for k in 0..N {
                let mut p = center + V(k as f32 - MID, 0., j as f32 - MID) * CELL;
                let h = height(p.0, p.2);
                p.1 = h.max(stones.top(p).unwrap_or(h));
                if p.1 > h + 0.001 {
                    b.peaks.push(p);
                }
                b.samples.push(p.1);
                b.substrate.push(h);
            }
        }
        b
    }
    fn floor(&self, p: V) -> f32 {
        self.interpolate(&self.samples, p)
    }
    fn interpolate(&self, grid: &[f32], p: V) -> f32 {
        if grid.is_empty() {
            return 0.;
        }
        let coord = |x: f32| (MID + x / CELL).clamp(0., N as f32 - 1.001);
        let u = coord(p.0 - self.center.0);
        let v = coord(p.2 - self.center.2);
        let k = u as usize + v as usize * N;
        let row = |i: usize| grid[i] + u.fract() * (grid[i + 1] - grid[i]);
        row(k) + v.fract() * (row(k + N) - row(k))
    }
}

fn heading(theta: f32) -> V {
    let (s, c) = theta.sin_cos();
    V(-TRACK_X * s, 0., TRACK_Z * c).unit()
}

fn stance(center: V, f: V, scale: f32, bed: &Bed) -> (V, V) {
    let side = f.cross(V::UP);
    let reach = 0.033 * scale;
    // Estimate slope on bare ground. Sampling a moving probe directly
    // on a stone would rock the shell twice as it came on and off it.
    let grade = |p| bed.interpolate(&bed.substrate, p);
    let along = grade(center + f * reach);
    let aft = grade(center - f * reach);
    let l = grade(center - side * (reach * 0.6));
    let r = grade(center + side * (reach * 0.6));
    let base = (along + aft + l + r) * 0.25;
    let mut up =
        (V::UP - f * ((along - aft) / (2. * reach)) - side * ((r - l) / (1.2 * reach))).unit();
    let mut lift = 0.0_f32;
    let mut pitch = 0.0_f32;
    let mut roll = 0.0_f32;
    let mut weight = 0.0;
    let plane = center + V::UP * base;
    for &p in &bed.peaks {
        let q = p - plane;
        let x = q.dot(f) / reach;
        let z = q.dot(side) / (reach * 0.60);
        let radius = x * x + z * z;
        if radius >= 3.1 {
            continue;
        }
        let h = (q.dot(up) - 0.0013 * scale).clamp(0., 0.007 * scale) * ease((3.1 - radius) / 2.55);
        lift = lift.max(h);
        pitch += h * h * x;
        roll += h * h * z;
        weight += h;
    }
    let denom = reach * (weight + 0.0006);
    up = (up - f * (pitch * 0.86 / denom) - side * (roll * 1.18 / denom)).unit();
    (plane + V::UP * (lift * 0.91), up)
}

const CYCLES: f32 = 64.;
fn stride(theta: f32) -> f32 {
    theta * CYCLES
}
fn step(theta: f32, slot: usize) -> (f32, f32) {
    let p =
        (stride(theta) / TAU - 0.106 * (slot / 2) as f32 + 0.46 * (slot % 2) as f32).rem_euclid(1.);
    let swing = ((p - 0.62) / 0.38).clamp(0., 1.);
    let delta = (0.31 + ease(swing) - p) * TAU / CYCLES;
    (theta + delta, 16. * (swing * (1. - swing)).powi(2))
}

pub(in crate::life) fn place(poses: &mut Poses, i: usize, t: f32, bed: Option<&Bed>) {
    let (point, theta) = crawler_path(i, t);
    let size = 1. - (i % 3) as f32 * 0.12;
    let forward = heading(theta);
    let (center, up) = match bed {
        Some(b) => stance(point, forward, size, b),
        None => (V(point.0, height(point.0, point.2), point.2), V::UP),
    };
    let side = forward.cross(up).unit();
    let along = up.cross(side);
    let mut pose = Pose {
        center: four(center, size),
        attitude: four(along, 0.),
        pelvic: four(up, 0.),
        breathing: [stride(theta), t + i as f32 * 2.61, i as f32, 1.],
        ..Pose::default()
    };
    if let Some(b) = bed {
        let mm = 0.001 * size;
        // Settle the feet in the slow part of the foraging cycle.
        let activity = ease((theta - crawler_path(i, t - 0.14).1) / 0.012);
        for slot in 0..2 * PAIRS {
            let leg = limb(slot);
            let (at, lift) = step(theta, slot);
            let lift = lift * (0.006 + 0.994 * activity);
            let dir = heading(at);
            let mut toe =
                crawler_at(i, at) + (dir * leg.foot.0 + dir.cross(V::UP) * leg.foot.2) * mm;
            toe.1 = b.floor(toe) + mm * (0.046 + lift * 2.48 * leg.size.sqrt());
            let q = (toe - center) / mm;
            let delta = V(q.dot(along), q.dot(up), q.dot(side)) - leg.foot;
            poses.feet.tips[i][slot] = four(delta, lift);
        }
        // Let the paired feelers skim the local bed, including the tail.
        for j in 0..4 {
            let sign = if j % 2 == 0 { -1. } else { 1. };
            let x = if j < 2 { 1. } else { -1. };
            let mut rise = 0.0_f32;
            for k in 0..8 {
                let u = 0.25 + k as f32 * 0.106;
                let p = center
                    + (along * (x * (31.7 + 50. * u))
                        + side * (sign * (4.45 + u * if j < 2 { 29. } else { 14.5 })))
                        * mm;
                rise = rise.max(((b.floor(p) - p.1) / mm - 0.65) / u);
            }
            pose.gaze[j] = rise.min(11.);
        }
    }
    poses.animals[SWIMMERS + i] = pose;
}

// The mount cancels travel and heading. Use the same gait on a flat plane.
#[allow(dead_code)]
pub fn mounted(poses: &mut Poses, t: f32) {
    let flat = Bed::default();
    place(poses, 0, t, Some(&flat));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mesh, street};

    fn xyz([x, y, z, _]: [f32; 4]) -> V {
        V(x, y, z)
    }
    #[test]
    fn planted_claws_stay_at_the_same_spot_while_crossing_the_chip() {
        let stones = street::drift(&mut Mesh::default());
        let bed = Bed::new(0, &stones);
        let mut poses = Poses::default();
        let mut last = [None; 2 * PAIRS];
        let mut checks = 0;
        let mut peak = 0.0_f32;
        let mut shift = 0.0_f32;
        let mut speed = 0.0_f32;
        let mut previous = None;
        let mut greatest = 0.0_f32;
        for frame in 0..780 {
            let t = frame as f32 / 60.;
            place(&mut poses, 0, t, Some(&bed));
            let pose = poses.animals[SWIMMERS];
            let center = xyz(pose.center);
            peak = peak.max(center.1 - height(center.0, center.2));
            if let Some(old) = previous {
                speed = speed.max((center - old).len());
            }
            previous = Some(center);
            let f = xyz(pose.attitude);
            let up = xyz(pose.pelvic);
            assert!(f.dot(up).abs() < 0.0001);
            for (i, prior) in last.iter_mut().enumerate() {
                let tip = poses.feet.tips[0][i];
                greatest = greatest.max(xyz(tip).len());
                if tip[3] > 0. {
                    *prior = None;
                    continue;
                }
                let p = limb(i).foot + xyz(tip);
                let pt = center + (f * p.0 + up * p.1 + f.cross(up) * p.2) * 0.001;
                if let Some(last) = *prior {
                    shift = shift.max((pt - last).len());
                    checks += 1;
                }
                *prior = Some(pt);
                assert!((pt.1 - bed.floor(pt)).abs() < 0.0001);
            }
        }
        assert!(greatest < 11.);
        assert!(checks > 10000 && shift < 0.00001);
        assert!((0.003..0.008).contains(&peak));
        assert!(speed < 0.0006);
    }

    #[test]
    fn rest_and_rig_are_finite_at_both_tessellations() {
        for fine in [true, false] {
            let mut mesh = Mesh::default();
            super::super::build(&mut mesh, SWIMMERS, fine);
            let mut legs = [false; 32];
            for v in &mesh.vertices {
                assert!(v.p.len() < 0.1 && (v.n.len() - 1.).abs() < 0.002);
                if v.material == 8. {
                    assert!(v.uv[0].fract() == 0. && (0.0..68.).contains(&v.uv[0]));
                    if v.uv[0] < 32. {
                        legs[v.uv[0] as usize] = true;
                    }
                }
            }
            assert!(
                mesh.indices
                    .chunks_exact(3)
                    .all(|tri| tri.iter().all(|&i| (i as usize) < mesh.vertices.len()))
            );
            assert!(legs.into_iter().all(|x| x));
        }
    }
}
