//! Briefly approach movement over clear sand, inspect it and pass by.
use super::{CRAWLERS, Pose, V, alarm::Crawlers, gait, height, swimmer};

#[derive(Default, Clone, Copy)]
pub(super) struct Look {
    pub yaw: f32,
    pub dip: f32,
    pub interest: f32,
    pub verify: f32,
    pub side: f32,
    pub flinch: f32,
    pub probe: [f32; 2],
    pub veer: f32,
    pub grounded: f32,
    pub launch: super::rest::Launch,
    pub alert: f32,
    pub reach: f32,
    pub grasp: f32,
    pub draw: [f32; 2],
    pub prey: super::hunt::Prey,
}

pub(super) fn bearing(p: &Pose, point: V) -> V {
    let [x, y, z, size] = p.center;
    let [a, _, b, _] = p.attitude;
    let f = V(a, 0., b).unit();
    let d = point - V(x, y, z);
    V(d.dot(f) - 0.135 * size, d.1, d.dot(f.cross(V::UP)))
}

// Test the corridor under the near lobe and both tips, including the
// proposed sidestep. A rising shoulder leaves room to look but not dive.
fn room(p: &Pose, side: f32) -> f32 {
    let [x, y, z, size] = p.center;
    let [a, b, c, _] = p.attitude;
    let f = V(a, b, c);
    let across = f.cross(V::UP).unit();
    let gap = |u, v| {
        let q = V(x, y, z) + (f * u + across * v) * size;
        (q.1 - height(q.0, q.2)) / size
    };
    let min = gap(0.04, side * 0.145)
        .min(gap(0.21, side * 0.11))
        .min(gap(0.21, side * 0.02));
    gait::ease((min - 0.06) / 0.058)
}

// Select by motion relative to the ground, not the animal's own passing
// speed. Only consider the exposed bed in the same hollow, ahead of the eyes.
fn sighting(id: usize, t: f32, shift: f32, crawlers: &Crawlers) -> Option<usize> {
    let p = swimmer(id, t + shift);
    if p.center[1] > -0.103 || p.gaze[1].abs() > 0.53 || p.breathing[1] > 0.255 {
        return None;
    }
    let mut best = None;
    let mut score = 0.;
    for (i, &(pool, _, _)) in CRAWLERS.iter().enumerate() {
        if pool != id {
            continue;
        }
        let crawler = &crawlers[i];
        if crawler.alarm.still_since(t).is_some() {
            continue;
        }
        let point = crawler.point(i, t);
        let d = bearing(&p, point);
        let r = d.0.hypot(d.2);
        if !(0.095..0.39).contains(&r) || d.0 < 0.43 * r {
            continue;
        }
        let travel = (point - crawler.point(i, t - 0.4)).len();
        if travel < 0.0018 || height(point.0, point.2) > -0.18 {
            continue;
        }
        let weight = travel * d.0 / (r * r);
        if weight > score {
            score = weight;
            best = Some(i);
        }
    }
    best
}

// Reconstruct the onset on a fixed half-second grid. Lock to one animal
// and require three clear seconds before another encounter. No mutable
// timer, including when seeking backwards or reconstructing a past wake.
fn encounter(id: usize, t: f32, shift: f32, crawlers: &Crawlers) -> Option<(usize, f32)> {
    let tick = (t * 2.).floor() * 0.5;
    let (i, at) = (0..6).rev().find_map(|j| {
        let at = tick - j as f32 * 0.5;
        sighting(id, at, shift, crawlers).map(|i| (i, at))
    })?;
    if (1..=6).any(|j| sighting(id, at - j as f32 * 0.5, shift, crawlers).is_some()) {
        return None;
    }
    // After disengaging let this particular crawler fade from memory.
    // Visibility on the preceding pass refreshes familiarity, without
    // making a different animal wait through the same refractory period.
    let ticks = super::rest::traits(id).memory_ticks;
    if (7..=ticks).any(|j| sighting(id, at - j as f32 * 0.5, shift, crawlers) == Some(i)) {
        return None;
    }
    Some((i, t - at))
}

#[cfg(test)]
pub(super) fn sample(id: usize, t: f32) -> (Pose, Look) {
    observe(id, t, 0., 1., &Crawlers::default())
}

// Keep the observed animal on world time even after a burst has
// advanced the swimmer along its own circuit.
pub(super) fn observe(
    id: usize,
    t: f32,
    shift: f32,
    attention: f32,
    crawlers: &Crawlers,
) -> (Pose, Look) {
    let time = t + shift;
    let activity = super::rest::activity(id, time);
    let (mut p, mut look) = inspect(id, t, shift, attention, activity, crawlers);
    super::rest::apply(id, time, attention, activity, &mut p, &mut look);
    (p, look)
}

fn inspect(
    id: usize,
    t: f32,
    shift: f32,
    attention: f32,
    activity: f32,
    crawlers: &Crawlers,
) -> (Pose, Look) {
    let mut p = swimmer(id, t + shift);
    if attention == 0. {
        return (p, Look::default());
    }
    let Some((i, age)) = encounter(id, t, shift, crawlers) else {
        return (p, Look::default());
    };
    // Ease off for the inspection, then regain the route gradually.
    // Keep the original travelling wave clock for the surface wake.
    let u = (age / 1.05).min(1.);
    let v = ((3. - age) / 1.95).min(1.);
    let lag = attention * 0.36 * gait::ease(u) * gait::ease(v);
    let pace = 1. - attention * 0.36 * 6. * (u * (1. - u) / 1.05 - v * (1. - v) / 1.95);
    let held = swimmer(id, t + shift - lag);
    p.center = held.center;
    p.attitude = held.attitude;
    p.breathing[1] = held.breathing[1] * pace;
    p.breathing[2] = held.breathing[2];
    p.gaze[2] = held.gaze[2];

    // Choose a side once, rather than flicking across the target as
    // the head passes it. Ease back onto the track after inspection.
    let start = t - age;
    let first = bearing(&swimmer(id, start + shift), crawlers[i].point(i, start));
    let side = (first.2 / 0.095).tanh();
    // Don't reacquire a stopped animal. Briefly check its last location
    // with the nearer comb, then release the turn before resuming patrol.
    let lost = crawlers[i].alarm.lost_motion(start, t);
    let follow = 1. - gait::ease((lost - 0.29) / 0.67);
    let approach = attention
        * follow
        * super::rest::traits(id).curiosity
        * (0.42 + 0.58 * activity)
        * gait::ease((age - 0.22) / 1.03)
        * gait::ease((3. - age) / 1.55)
        * room(&p, side)
        * (1. - p.gaze[2]);
    let [a, _, b, _] = p.attitude;
    let across = V(-b, 0., a).unit();
    let offset = (across * (0.046 * side) - V::UP * 0.019) * (approach * p.center[3]);
    p.center[0] += offset.0;
    p.center[1] += offset.1;
    p.center[2] += offset.2;
    let point = crawlers[i].point(i, t);
    let d = bearing(&p, point);
    let visible = gait::ease((d.0 + 0.055) / 0.15);
    let strength = attention * follow * visible * gait::ease((3. - age) / 1.1);
    let interest = strength * gait::ease(age / 0.44);
    let verify = interest * gait::ease((lost - 0.05) / 0.24) * gait::ease((0.74 - lost) / 0.35);
    let aim = strength * gait::ease((age - 0.18) / 0.70);
    // Keep the tips above sand, particularly when already hovering low.
    let [x, y, z, size] = p.center;
    let clearance = (y - height(x + 0.19 * size * a, z + 0.19 * size * b)) / size;
    let dip = 0.13 * aim * gait::ease((clearance - 0.05) / 0.05) * (1. - 0.85 * p.gaze[2]);
    // A short differential stroke before the head turns. Leave a little
    // movement at the rear as the front lobes relax.
    p.breathing[3] = side * 0.38 * interest * (1. - gait::ease((age - 0.55) / 0.82));
    for (j, power) in p.pelvic.iter_mut().enumerate() {
        *power *= 1. - 0.38 * interest * (1. - 0.18 * j as f32);
    }
    let yaw = 0.36 * aim * (1.8 * d.2.atan2(d.0.max(0.03))).tanh();
    (
        p,
        Look {
            yaw,
            dip,
            interest,
            verify,
            side,
            ..Look::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{SWIMMERS, Spine, crawler_path};

    #[test]
    fn clear_sand_allows_a_closer_look_but_a_rising_bed_does_not() {
        let t = 36.75;
        let (p, look) = sample(0, t);
        let held = swimmer(0, t - 0.36 * gait::ease((3. - 1.25) / 1.95));
        let target = crawler_path(2, t).0;
        let distance = |q: Pose| {
            let [x, _, z, _] = q.center;
            (target - V(x, 0., z)).len()
        };
        assert!(look.interest > 0.5 && p.center[1] < held.center[1] - 0.006);
        assert!(distance(p) < distance(held) - 0.01);
        let mut lip = held;
        lip.center[0] = -3.2;
        lip.center[2] = 0.20;
        lip.attitude = [0., 0., 1., 0.];
        assert_eq!(room(&lip, 1.), 0.);
    }

    #[test]
    fn an_encounter_slows_travel_and_aims_the_head_before_releasing() {
        for id in 0..SWIMMERS {
            let (target, start) = (0..240)
                .find_map(|j| {
                    let t = j as f32 * 0.5;
                    let (i, age) = encounter(id, t, 0., &Crawlers::default())?;
                    (age == 0.).then_some((i, t))
                })
                .unwrap();
            assert_eq!(CRAWLERS[target].0, id);
            let (slow, look) = sample(id, start + 0.5);
            assert!(slow.breathing[1] < 0.8 * swimmer(id, start + 0.5).breathing[1]);
            assert!(look.interest > 0.5 && look.yaw.abs() < 0.2);
            let t = start + 0.9;
            let (root, look) = sample(id, t);
            let (point, _) = crawler_path(target, t);
            let [x, _, z, size] = root.center;
            let facing = |look| {
                let (head, axis) = Spine::trunk(id, &root, look).axis(0.14);
                let to = point - V(x, 0., z) - head * size;
                V(axis.0, 0., axis.2).unit().dot(V(to.0, 0., to.2).unit())
            };
            assert!(facing(look) > facing(Look::default()), "swimmer {id}");
            assert!(look.dip > 0.);
            assert_eq!(
                encounter(id, start + 2.9, 0., &Crawlers::default())
                    .unwrap()
                    .0,
                target
            );
            let (end, look) = inspect(id, start + 3., 0., 1., 1., &Crawlers::default());
            assert_eq!(look.interest, 0.);
            assert_eq!(end.center, swimmer(id, start + 3.).center);
        }
    }

    #[test]
    fn seeing_the_same_crawler_again_soon_does_not_restart_the_inspection() {
        assert_eq!(encounter(1, 24.5, 0., &Crawlers::default()), Some((3, 0.)));
        assert_eq!(sighting(1, 33.5, 0., &Crawlers::default()), Some(3));
        assert_eq!(encounter(1, 33.5, 0., &Crawlers::default()), None);
        assert_eq!(encounter(1, 85.5, 0., &Crawlers::default()), Some((3, 0.)));
        assert_eq!(encounter(1, 33.5, 0., &Crawlers::default()), None);
    }

    #[test]
    fn stopping_and_replaying_cannot_retrigger_the_same_sighting() {
        for id in 0..SWIMMERS {
            let mut last = -10.;
            let mut route = f32::NEG_INFINITY;
            for k in 0..3000 {
                let t = k as f32 * 0.05;
                let (p, look) = sample(id, t);
                assert!(p.attitude[3] > route && p.attitude[3] - route < 0.1 || k == 0);
                route = p.attitude[3];
                if let Some((_, age)) = encounter(id, t, 0., &Crawlers::default()) {
                    if age == 0. {
                        assert!(t - last > 3.);
                        last = t;
                    }
                    let (replay, again) = sample(id, t);
                    assert_eq!(p.center, replay.center);
                    assert_eq!(look.yaw, again.yaw);
                }
            }
        }
    }
}
