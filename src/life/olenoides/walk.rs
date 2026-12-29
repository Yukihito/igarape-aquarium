//! Contact is evaluated in world space at the middle of each stance.
//! The animal moves over planted tips, even on the inside of a turn.
use super::{
    Pose, TAIL, TAU, V,
    behavior::{Posture, Startle},
    ease,
    forage::{Contact, Walker},
    four,
    limbs::{PAIRS, feeler, limb, plate},
    thorax::{EXTEND, FLEX, hinge},
};
use crate::{
    abi::{PLATE_COUNT, PROBE_NODES},
    life::{Poses, SWIMMERS, crawler_center},
    street::{Stones, height},
};

const N: usize = 155;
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
    pub(super) fn landmarks(&self) -> Vec<V> {
        let mut crests: Vec<_> = self
            .peaks
            .iter()
            .map(|&p| V(p.0, p.1 - self.interpolate(&self.substrate, p), p.2))
            .filter(|q| q.1 > 0.0021)
            .collect();
        crests.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut stones = Vec::new();
        for p in crests {
            if stones.iter().all(|&q| (p - q).len() > 0.018) {
                stones.push(p);
            }
        }
        stones
    }
    pub(super) fn loose(&self, p: V) -> bool {
        self.floor(p) - self.interpolate(&self.substrate, p) < 0.00035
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

type Frames = [[f32; 4]; PLATE_COUNT];
const STRAIGHT: Frames = [[1., 0., 0., 0.]; PLATE_COUNT];

fn apply([c, s, x, y]: [f32; 4], p: V) -> V {
    V(c * p.0 - s * p.1 + x, s * p.0 + c * p.1 + y, p.2)
}
fn inverse([c, s, x, y]: [f32; 4], p: V) -> V {
    let q = p - V(x, y, 0.);
    V(c * q.0 + s * q.1, c * q.1 - s * q.0, q.2)
}

fn station(k: usize) -> f32 {
    match k {
        0 => 39.,
        PLATE_COUNT => -38.,
        _ => hinge(k - 1).0,
    }
}

// Fit the support profile with rigid links, propagating from the central
// tergite towards both shields. A joint has one position in both frames.
// The stops are reconstruction choices, not measured fossil angles.
fn articulate(h: [f32; PLATE_COUNT + 1]) -> Frames {
    const MID_PLATE: usize = TAIL / 2;
    let mut frames = STRAIGHT;
    let slope = |i: usize| (h[i] - h[i + 1]).atan2(station(i) - station(i + 1));
    // A long shield spans several leg pairs. Share its pitch change
    // across the neighbouring short links before enforcing the stops.
    let mut angles: [f32; PLATE_COUNT] = std::array::from_fn(slope);
    for i in (1..MID_PLATE).chain((MID_PLATE + 1..TAIL).rev()) {
        let a = angles[i];
        angles[i] = if i < MID_PLATE {
            a.clamp(angles[i - 1] - EXTEND, angles[i - 1] + FLEX)
        } else {
            a.clamp(angles[i + 1] - FLEX, angles[i + 1] + EXTEND)
        };
    }
    for i in (0..=MID_PLATE).rev().chain(MID_PLATE + 1..=TAIL) {
        let (pivot, target) = if i == MID_PLATE {
            let p = V(0., 9.25, 0.);
            (p, p)
        } else {
            let front = i < MID_PLATE;
            let step = if front { 1. } else { -1. };
            let adjacent = if front { i + 1 } else { i - 1 };
            let p = hinge(i.min(adjacent));
            let a = angles[adjacent];
            let bend = ((angles[i] - a) * step).clamp(-FLEX, EXTEND);
            angles[i] = a + step * bend;
            (p, apply(frames[adjacent], p))
        };
        let angle = angles[i];
        let (s, c) = angle.sin_cos();
        let shift = target - apply([c, s, 0., 0.], pivot);
        frames[i] = [c, s, shift.0, shift.1];
    }
    frames
}

fn stance(center: V, f: V, scale: f32, bed: &Bed, posture: &mut Posture) -> (V, V, Frames) {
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
    let mm = 0.001 * scale;
    let plane = center + V::UP * base;
    // Use broad support across the belly on bare sand. A quadratic
    // through the fore, middle and aft samples rejects grain-scale noise.
    let mid = (2. * grade(center) + l + r) * 0.25;
    let bow = ((along + aft) * 0.5 - mid).clamp(-2. * mm, 2. * mm);
    let sand: [f32; PLATE_COUNT + 1] = std::array::from_fn(|k| {
        let d = station(k) / 33.;
        (mid - base + bow * d * d) / mm
    });
    let mut profile = sand;
    let mut roll = 0.;
    let mut weight = 0.;
    for &p in &bed.peaks {
        let q = (p - plane) / mm;
        let x = q.dot(f);
        let z = q.dot(side);
        if x.abs() > 85. || z.abs() > 27. {
            continue;
        }
        // The feet bridge a patch of bed, not a single sample. Let the
        // load transfer gradually as each station passes over the crest.
        let h = (q.dot(up) - 1.3).min(7.);
        posture.ahead(x, z, h);
        let lateral = ease((27. - z.abs()) / 20.);
        if h <= -2. {
            continue;
        }
        for (k, y) in profile.iter_mut().enumerate() {
            let d = (station(k) - x) / 46.;
            let w = lateral * (1. - d * d).max(0.).powi(3);
            *y = y.max(sand[k] + (h - sand[k]) * w);
        }
        let support = h.max(0.) * lateral * ease((58. - x.abs()) / 37.);
        roll += support * support * z;
        weight += support;
    }
    up = (up - side * (roll / (550. * (weight + 0.6)))).unit();
    posture.adjust(&mut profile, station);
    let lift = (profile[TAIL / 2] + profile[TAIL / 2 + 1]) * 0.5;
    (plane + V::UP * (lift * mm), up, articulate(profile))
}

const CYCLES: f32 = 64.;
fn stride(theta: f32) -> f32 {
    theta * CYCLES
}
pub(super) fn scale(i: usize) -> f32 {
    1. - (i % 3) as f32 * 0.12
}

pub(super) fn plant(anchor: Contact, foot: V, size: f32) -> V {
    let dir = anchor.forward;
    anchor.point + (dir * foot.0 + dir.cross(V::UP) * foot.2) * (0.001 * size)
}

fn cycle(theta: f32, slot: usize) -> f32 {
    stride(theta) / TAU - 0.106 * (slot / 2) as f32 + 0.46 * (slot % 2) as f32
}

const MID_STANCE: f32 = 0.31;

// Even at the fastest recovery the 8 Hz encounter clock samples each
// stride at least once. Use the same anchor as the rig, not the tick pose.
pub(super) fn loaded_step(before: f32, after: f32, slot: usize) -> Option<f32> {
    let end = cycle(after, slot);
    let load = (end - MID_STANCE).floor() + MID_STANCE;
    (cycle(before, slot) < load).then_some(after + (load - end) * TAU / CYCLES)
}

fn step(theta: f32, slot: usize) -> (f32, f32) {
    let p = cycle(theta, slot).rem_euclid(1.);
    let swing = ((p - 2. * MID_STANCE) / (1. - 2. * MID_STANCE)).clamp(0., 1.);
    let delta = (MID_STANCE + ease(swing) - p) * TAU / CYCLES;
    (theta + delta, 16. * (swing * (1. - swing)).powi(2))
}

pub(in crate::life) fn place(
    poses: &mut Poses,
    i: usize,
    t: f32,
    bed: Option<&Bed>,
    walker: &Walker,
) {
    let alarm = walker.alarm;
    let clock = alarm.clock(t);
    let (at, theta, search) = walker.sample(i, clock);
    let point = at.point;
    let (previous, phase, _) = walker.sample(i, alarm.clock(t - 0.14));
    let pace = (theta - phase) / 0.012;
    // A defensive halt is not a foraging pause.
    let forage = (theta - walker.sample(i, clock - 0.14).1) / 0.012;
    let mut posture = Posture::new(i, clock, forage, alarm.curl(t));
    let size = scale(i);
    let forward = at.forward;
    let (center, up, frames) = match bed {
        Some(b) => stance(point, forward, size, b, &mut posture),
        None => (
            V(point.0, height(point.0, point.2), point.2),
            V::UP,
            STRAIGHT,
        ),
    };
    poses.plates.frames[i] = frames;
    let side = forward.cross(up).unit();
    let along = up.cross(side);
    let pose = Pose {
        center: four(center, size),
        attitude: four(along, posture.curl),
        pelvic: four(up, 0.),
        breathing: [stride(theta), t + i as f32 * 2.61, posture.probe, 1.],
        ..Pose::default()
    };
    if let Some(b) = bed {
        let mm = 0.001 * size;
        // Settle the feet in the slow part of the foraging cycle.
        let activity = ease(pace);
        for slot in 0..2 * PAIRS {
            let leg = limb(slot);
            let (at, lift) = step(theta, slot);
            let tuck = alarm.tuck(t, slot);
            let lift = lift * (0.006 + 0.994 * activity) * (1. - tuck);
            let anchor = walker.anchor(i, at);
            let mut foot = leg.foot;
            foot.2 -= (foot.2 - leg.root.2) * 0.34 * tuck;
            foot.0 -= (foot.0 - leg.root.0) * 0.39 * tuck;
            let mut toe = plant(anchor, foot, size);
            let clearance = lift * 2.48 + tuck * (2.15 + 1.3 * (1. - tuck));
            toe.1 = b.floor(toe) + mm * (0.046 + clearance * leg.size.sqrt());
            let q = (toe - center) / mm;
            // The shader bends each leg in its own plate frame, then
            // rotates the whole assembly. Invert in the opposite order.
            let delta = inverse(
                frames[plate(slot / 2)],
                V(q.dot(along), q.dot(up), q.dot(side)),
            ) - leg.foot;
            poses.feet.tips[i][slot] = four(delta, lift + tuck);
        }
        for j in 0..4 {
            let shield = frames[if j < 2 { 0 } else { TAIL }];
            poses.plates.probes[i][j] = probe_chain(
                j,
                clock + i as f32 * 2.61,
                posture.probe,
                if j < 2 {
                    search[j] + 0.23 * alarm.check(t, j) - 0.095 * posture.curl
                } else {
                    // Stiffer cerci trail the turn together, with a slight delay.
                    let lag = 0.83 * forward.dot(previous.forward.cross(V::UP));
                    if j == 2 { -lag } else { lag }
                },
                shield,
                |q| {
                    let p = center + (along * q.0 + up * q.1 + side * q.2) * mm;
                    (b.floor(p) - p.1) / mm
                },
            );
        }
    }
    poses.animals[SWIMMERS + i] = pose;
}

// Bend successive lengths, rather than fanning a rigid whisker sideways.
// Each rests just above the actual bed in the tilted shield frame.
fn probe_chain(
    j: usize,
    t: f32,
    searching: f32,
    bend: f32,
    shield: [f32; 4],
    floor: impl Fn(V) -> f32,
) -> [[f32; 4]; PROBE_NODES] {
    let front = j < 2;
    let f = if front { 1. } else { -1. };
    let side = if j % 2 == 0 { -1. } else { 1. };
    let clock = t * if front { 1.91 } else { 1.24 } + j as f32 * 3.89;
    let search = if front { searching } else { 0. };
    let probe = ease(((clock * 0.67 + 1.3).sin() - 0.16) / 0.76);
    let mut prev = feeler(front, side, 0.);
    let mut tip = prev;
    let mut sway_prev = 0.;
    std::array::from_fn(|k| {
        let u = (k + 1) as f32 / PROBE_NODES as f32;
        let rest = feeler(front, side, u);
        let seg = rest - prev;
        let len = seg.0.hypot(seg.2);
        let angle = (seg.2 * side).atan2(seg.0 * f);
        // Arrest the sweep in its current phase. Only the flexible
        // distal links of the antennae draw in slightly during bracing.
        let sway = u
            * u
            * if front {
                8.2 * (0.48 + 0.52 * probe + 0.32 * search)
                    * ((clock - 2.31 * u).sin() + 0.43 * (2.74 * clock - 4.9 * u).sin())
            } else {
                0.85 * (clock - 0.6 * u).sin()
            };
        let dir = angle + (sway - sway_prev) / len + u * u * bend;
        let (sn, cs) = dir.sin_cos();
        tip.0 += f * len * cs;
        tip.2 += side * len * sn;
        let lift = if front {
            0.62 + 0.97 * (clock * 1.27 - 3.8 * u).cos() + 1.98 * probe + 2.6 * bend
        } else {
            0.30 * (clock - 0.6 * u).cos()
        };
        tip.1 = rest.1 + u * u * lift - u * (shield[1] * f * 36.).clamp(0., 6.);
        let gap = floor(apply(shield, tip));
        let skim = (0.45 + 0.28 * (clock - 2. * u).sin()).max(0.2);
        let correction = (gap + skim) * ease((u - 0.36) / 0.64) * search;
        tip.1 += correction.max(gap + 0.29).min(13.) / shield[0];
        prev = rest;
        sway_prev = sway;
        four(tip - rest, (dir - angle) * f * side)
    })
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Mount {
    #[default]
    Flat,
    Crossing,
    Alert,
}

// Preserve the relief and stones of the actual first route for inspection.
pub fn mounted(poses: &mut Poses, t: f32, mount: Mount) {
    static ROUTE: std::sync::OnceLock<Bed> = std::sync::OnceLock::new();
    let flat = Bed::default();
    let bed = if mount == Mount::Crossing {
        ROUTE.get_or_init(|| Bed::new(0, &crate::street::drift(&mut crate::Mesh::default())))
    } else {
        &flat
    };
    let (t, alarm) = if mount == Mount::Alert {
        (t + 4.8, Startle::exhibit())
    } else {
        (t, Startle::default())
    };
    let mut walker = Walker::default();
    walker.alarm = alarm;
    place(poses, 0, t, Some(bed), &walker);
    let pose = &mut poses.animals[SWIMMERS];
    let [x, y, z, _] = pose.center;
    pose.pelvic[3] = y - bed.interpolate(&bed.substrate, V(x, 0., z));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Material as Mat;
    use crate::{Mesh, street};

    fn xyz([x, y, z, _]: [f32; 4]) -> V {
        V(x, y, z)
    }
    #[test]
    fn planted_claws_stay_put_across_the_chip_and_through_exploratory_turns() {
        let stones = street::drift(&mut Mesh::default());
        let bed = Bed::new(0, &stones);
        assert!(bed.loose(bed.center));
        assert!(bed.landmarks().iter().any(|&p| !bed.loose(p)));
        let mut poses = Poses::default();
        let mut last = [None; 2 * PAIRS];
        let mut checks = 0;
        let mut peak = 0.0_f32;
        let mut shift = 0.0_f32;
        let mut speed = 0.0_f32;
        let mut previous = None;
        let mut greatest = 0.0_f32;
        let walker = Walker::new(0, &bed);
        for frame in 0..80 * 60 {
            let t = frame as f32 / 60.;
            place(&mut poses, 0, t, Some(&bed), &walker);
            let pose = poses.animals[SWIMMERS];
            let center = xyz(pose.center);
            let frames = poses.plates.frames[0];
            for j in 0..TAIL {
                let p = hinge(j);
                assert!((apply(frames[j], p) - apply(frames[j + 1], p)).len() < 1e-5);
                let angle = |i: usize| frames[i][1].atan2(frames[i][0]);
                assert!((-FLEX - 1e-5..=EXTEND + 1e-5).contains(&(angle(j) - angle(j + 1))));
            }
            let head = frames[0][1];
            let tail = frames[TAIL][1];
            match frame {
                120 => assert!(head > 0.08 && tail.abs() < 0.04),
                570 => assert!(head < -0.10 && tail > 0.10),
                780 => assert!(head.abs() < 0.04 && tail < -0.07),
                _ => {}
            }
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
                let p = apply(
                    poses.plates.frames[0][plate(i / 2)],
                    limb(i).foot + xyz(tip),
                );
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
    fn one_print_per_stride_at_the_planted_position() {
        for slot in 0..2 * PAIRS {
            let mut count = 0;
            let turn = TAU / CYCLES;
            let start = 17.123;
            for tick in 1..=100 {
                let t = |k: i32| start + turn * k as f32 / 5.;
                if let Some(mid) = loaded_step(t(tick - 1), t(tick), slot) {
                    count += 1;
                    for phase in [mid - 0.28 * turn, mid, mid + 0.28 * turn] {
                        let (anchor, lift) = step(phase, slot);
                        assert_eq!(lift, 0.);
                        assert!((anchor - mid).abs() < 0.00001);
                    }
                }
            }
            assert_eq!(count, 20);
            assert!(loaded_step(start, start, slot).is_none());
        }
    }

    #[test]
    fn inspecting_and_anticipating_have_opposite_head_pitch() {
        let mut poses = Poses::default();
        let flat = Bed::default();
        place(&mut poses, 0, 7.95, Some(&flat), &Walker::default());
        let head = poses.plates.frames[0][0];
        assert!(head[1] < -0.05);
        for j in 0..2 {
            let rest = feeler(true, if j == 0 { -1. } else { 1. }, 1.);
            let tip = rest + xyz(poses.plates.probes[0][j][PROBE_NODES - 1]);
            assert!((0.1..1.6).contains(&apply(head, tip).1));
        }

        let mut bed = Bed::default();
        bed.peaks.push(V(0.061, 0.007, 0.));
        let mut posture = Posture::default();
        let (center, _, frames) = stance(V::default(), V(1., 0., 0.), 1., &bed, &mut posture);
        assert!(posture.raise > 0.9 && frames[0][1] > 0.09);
        // The first movement is local to the head. Allow a small
        // displacement at the shared pivots, measured in model mm.
        let tail = V(-38., 9., 0.);
        assert!(
            center.1.abs() < 0.00002 && (apply(frames[TAIL], tail) - tail).len() < 0.05,
            "{center:?} {:?}",
            frames[TAIL]
        );
        bed.peaks[0].2 = 0.035;
        let (_, _, frames) = stance(
            V::default(),
            V(1., 0., 0.),
            1.,
            &bed,
            &mut Posture::default(),
        );
        assert_eq!(frames, STRAIGHT);
    }

    #[test]
    fn startle_braces_some_pairs_while_the_rest_lift_and_fold() {
        let mut poses = Poses::default();
        mounted(&mut poses, 4.85, Mount::Alert);
        let frames = poses.plates.frames[0];
        assert!(frames[0][1] < -0.07 && frames[TAIL][1] > 0.07);
        for slot in 0..2 * PAIRS {
            let pair = slot / 2;
            let leg = limb(slot);
            let p = apply(
                frames[plate(pair)],
                leg.foot + xyz(poses.feet.tips[0][slot]),
            );
            let altitude = p.1 + poses.animals[SWIMMERS].pelvic[3] * 1000.;
            if matches!(pair, 4 | 7 | 10) {
                assert!(altitude < 0.10, "support {slot}: {altitude}");
            } else {
                assert!(
                    altitude > 1.2 && p.2.abs() < leg.foot.2.abs() - 1.,
                    "tuck {slot} {p:?}"
                );
            }
        }
        for j in 0..4 {
            let tip = feeler(j < 2, if j % 2 == 0 { -1. } else { 1. }, 1.)
                + xyz(poses.plates.probes[0][j][PROBE_NODES - 1]);
            assert!(
                if j < 2 { tip.0 > 68. } else { tip.0 < -70. },
                "feeler {j}: {tip:?}"
            );
        }
    }

    #[test]
    fn alert_holds_the_current_sweep_then_tests_with_one_antenna() {
        let mut poses = Poses::default();
        let mut sample = |t| {
            mounted(&mut poses, t, Mount::Alert);
            poses.plates.probes[0]
        };
        let initial = sample(4.2);
        let held = sample(4.85);
        assert_eq!(held, sample(5.7));
        let distance = |a: [f32; 4], b: [f32; 4]| (a[0] - b[0]).hypot(a[2] - b[2]);
        for frame in 1..=60 {
            let current = sample(4.2 + frame as f32 / 60.);
            for j in 0..4 {
                for k in 0..PROBE_NODES {
                    assert!(distance(initial[j][k], current[j][k]) < 5.);
                }
            }
        }
        let test = sample(6.23);
        for j in 0..4 {
            let k = PROBE_NODES - 1;
            let shift = distance(held[j][k], test[j][k]);
            assert!(
                if j == 1 { shift > 1. } else { shift < 0.5 },
                "tip {j}: {shift}"
            );
        }
    }

    #[test]
    fn rest_and_rig_are_finite_at_both_tessellations() {
        for fine in [true, false] {
            let mut mesh = Mesh::default();
            super::super::build(&mut mesh, SWIMMERS, fine);
            let mut legs = [false; 32];
            for v in &mesh.vertices {
                assert!(v.p.len() < 0.1 && (v.n.len() - 1.).abs() < 0.002);
                if v.material == Mat::TrilobiteLimb.raw() {
                    assert!(v.uv[0].fract() == 0. && (0.0..68.).contains(&v.uv[0]));
                    let slot = v.uv[0] as usize;
                    let expected = match slot {
                        0..=63 => plate((slot % 32) / 2),
                        64 | 65 => 0,
                        _ => TAIL,
                    };
                    assert_eq!(v.jaw_gill, [expected as f32, 0.]);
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
