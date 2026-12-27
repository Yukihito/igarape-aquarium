//! Briefly orient toward movement over sand. This is a visual hypothesis,
//! with no bite, contact sensing or pursuit of the trilobite.
use super::{CRAWLERS, Pose, V, crawler_path, gait, height, swimmer};

#[derive(Default, Clone, Copy)]
pub(super) struct Look {
    pub yaw: f32,
    pub dip: f32,
    pub interest: f32,
    pub side: f32,
    pub flinch: f32,
    pub veer: f32,
}

fn bearing(p: &Pose, point: V) -> V {
    let [x, y, z, size] = p.center;
    let [a, _, b, _] = p.attitude;
    let f = V(a, 0., b).unit();
    let d = point - V(x, y, z);
    V(d.dot(f) - 0.135 * size, d.1, d.dot(f.cross(V::UP)))
}

// Select by motion relative to the ground, not the animal's own passing
// speed. Only consider the exposed bed in the same hollow, ahead of the eyes.
fn sighting(id: usize, t: f32, shift: f32) -> Option<usize> {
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
        let (point, _) = crawler_path(i, t);
        let d = bearing(&p, point);
        let r = d.0.hypot(d.2);
        if !(0.095..0.39).contains(&r) || d.0 < 0.43 * r {
            continue;
        }
        let travel = (point - crawler_path(i, t - 0.4).0).len();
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
fn encounter(id: usize, t: f32, shift: f32) -> Option<(usize, f32)> {
    let tick = (t * 2.).floor() * 0.5;
    let (i, at) = (0..6).rev().find_map(|j| {
        let at = tick - j as f32 * 0.5;
        sighting(id, at, shift).map(|i| (i, at))
    })?;
    if (1..=6).any(|j| sighting(id, at - j as f32 * 0.5, shift).is_some()) {
        return None;
    }
    Some((i, t - at))
}

#[cfg(test)]
pub(super) fn sample(id: usize, t: f32) -> (Pose, Look) {
    observe(id, t, 0., 1.)
}

// Keep the observed animal on world time even after a burst has
// advanced the swimmer along its own circuit.
pub(super) fn observe(id: usize, t: f32, shift: f32, attention: f32) -> (Pose, Look) {
    let mut p = swimmer(id, t + shift);
    if attention == 0. {
        return (p, Look::default());
    }
    let Some((i, age)) = encounter(id, t, shift) else {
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

    let (point, _) = crawler_path(i, t);
    let d = bearing(&p, point);
    let side = (d.2 / 0.095).tanh();
    let visible = gait::ease((d.0 + 0.055) / 0.15);
    let strength = attention * visible * gait::ease((3. - age) / 1.1);
    let interest = strength * gait::ease(age / 0.44);
    let aim = strength * gait::ease((age - 0.18) / 0.70);
    // Keep the tips above sand, particularly when already hovering low.
    let [x, y, z, size] = p.center;
    let [a, _, b, _] = p.attitude;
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
            side,
            ..Look::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{SWIMMERS, Spine};

    #[test]
    fn an_encounter_slows_travel_and_aims_the_head_before_releasing() {
        for id in 0..SWIMMERS {
            let (target, start) = (0..240)
                .find_map(|j| {
                    let t = j as f32 * 0.5;
                    let (i, age) = encounter(id, t, 0.)?;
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
            assert_eq!(encounter(id, start + 2.9, 0.).unwrap().0, target);
            let (end, look) = sample(id, start + 3.);
            assert_eq!(look.interest, 0.);
            assert_eq!(end.center, swimmer(id, start + 3.).center);
        }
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
                if let Some((_, age)) = encounter(id, t, 0.) {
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
