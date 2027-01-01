//! A speculative pause on sand. All decisions use route time and a
//! bounded history so pause, replay and the specimen viewer agree.
use super::{
    Swimmer, V,
    attention::Look,
    gait::{self, ease},
    height, swimmer,
};

#[derive(Clone, Copy)]
pub(super) struct Traits {
    pub curiosity: f32,
    pub memory_ticks: usize,
    initiative: f32,
    rest_threshold: f32,
}

pub(super) fn traits(id: usize) -> Traits {
    [
        // Investigate readily, often settle after a run.
        Traits {
            curiosity: 1.08,
            memory_ticks: 22,
            initiative: 0.52,
            rest_threshold: 0.43,
        },
        // Inspect at a distance, linger on the sand and remember longer.
        Traits {
            curiosity: 0.66,
            memory_ticks: 34,
            initiative: 0.37,
            rest_threshold: 0.37,
        },
        // Keep swimming and return to new movement sooner.
        Traits {
            curiosity: 0.90,
            memory_ticks: 16,
            initiative: 0.72,
            rest_threshold: 0.51,
        },
    ][id]
}

pub(super) fn activity(id: usize, t: f32) -> f32 {
    let i = id as f32;
    let drive =
        traits(id).initiative + 0.19 * (0.29 * t + i).sin() + 0.11 * (0.13 * t - 2. * i).sin();
    (drive + 0.86 * (0.40 - gait::workload(id, t))).clamp(0., 1.)
}

// Pick a patch once, as the leading lobes start to slow. Don't change
// the decision halfway down as the preceding work leaves the time window.
fn bed(id: usize, middle: f32) -> Option<(V, V)> {
    let anchor = swimmer(id, middle);
    let V(x, _, z) = anchor.center;
    let size = anchor.size;
    let V(a, _, b) = anchor.forward;
    let f = V(a, 0., b).unit();
    let across = f.cross(V::UP);
    let floor = |u, v| {
        let q = V(x, 0., z) + (f * u + across * v) * size;
        height(q.0, q.2)
    };
    // Sample the load-bearing belly and leave a film over the grit.
    let y = (floor(0., 0.) + size * 0.021)
        .max(floor(0.04, 0.) + size * 0.021)
        .max(floor(-0.042, 0.) + size * 0.0195)
        + 0.0015;
    if y > -0.18
        || [
            (0.18, 0., 0.016),
            (0., 0.09, 0.011),
            (0., -0.09, 0.011),
            (-0.2, 0., 0.01),
            (-0.21, -0.055, 0.009),
            (-0.21, 0.055, 0.009),
        ]
        .into_iter()
        .any(|(u, v, h)| y - floor(u, v) < size * h)
    {
        return None;
    }
    Some((V(x, y, z), f))
}

// A deliberate start off the bed. Lift and cup the blades, then press
// water down and aft. A smaller second stroke carries the animal into
// the existing cruise cycle. Times are relative to the leading pair.
#[derive(Clone, Copy, Default)]
pub(super) struct Launch {
    pub age: f32,
    pub weight: f32,
}

impl Launch {
    // Match the free rim in deform(). Delay the rear bank, including
    // the start of its recovery, so the impulse travels down the body.
    pub fn rim(self, u: f32, side: f32, cruise: f32) -> f32 {
        let t = self.age - 0.52 * u - 0.012 * side;
        let ramp = |start, end| ease((t - start) / (end - start));
        let first = ramp(0., 0.30);
        let end = ramp(1.22, 1.51);
        let rim = 1.14 * first - 1.47 * ramp(0.30, 0.56) + 1.22 * ramp(0.56, 0.94)
            - 1.51 * ramp(0.94, 1.22)
            + 0.62 * end;
        cruise * (1. - self.weight * (first - end)) + self.weight * rim
    }

    // The anterior blades bear the load first. Let the nose rise a few
    // millimetres before the trailing bank catches up.
    pub fn pitch(self) -> f32 {
        let lead = |t| ease((t - 0.43) / 0.39) * ease((1.19 - t) / 0.46);
        self.weight * (0.057 * lead(self.age) + 0.033 * lead(self.age - 0.64))
    }

    // Pressure arrives along the bank as the two downstrokes in rim()
    // pass the broad lobes. Return travel and its derivative together.
    fn push(self) -> (f32, f32) {
        let press = |start: f32, duration: f32, distance: f32| {
            let u = ((self.age - start) / duration).clamp(0., 1.);
            (distance * ease(u), distance * 6. * u * (1. - u) / duration)
        };
        let (a, da) = press(0.53, 0.66, 0.018);
        let (b, db) = press(1.15, 0.78, 0.014);
        (a + b, da + db)
    }

    fn rise(self) -> f32 {
        // Integrate the two pushes with a short lag after the forward
        // blades start pressing. The second impulse overlaps the glide.
        0.66 * ease((self.age - 0.49) / 0.77) + 0.34 * ease((self.age - 1.10) / 0.78)
    }
}

pub(super) fn apply(id: usize, t: f32, calm: f32, drive: f32, p: &mut Swimmer, look: &mut Look) {
    // Vary thrust most in straight swimming. Keep the launch and strong
    // steering strokes, and leave the travelling wave clock intact.
    let cruise = calm * (1. - p.settle) * (1. - p.steering.now.abs());
    for power in &mut p.power {
        *power *= 1. + (drive - 0.56) * 0.52 * cruise;
    }
    let pause = gait::pause(id, t);
    let age = t - pause.middle;
    if age <= -pause.half || age >= pause.half + 1.25 || calm == 0. {
        return;
    }
    let enter = pause.middle - pause.half;
    let need = gait::workload(id, enter - 1.5) + 0.22 * (0.5 - activity(id, enter));
    if need < traits(id).rest_threshold {
        return;
    }
    let Some((anchor, forward)) = bed(id, pause.middle) else {
        return;
    };
    let descend = ease((age + pause.half) / 1.65);
    // After a lighter run, lift a little sooner and spend the extra
    // time hovering. Keep the patrol clock continuous on departure.
    let early = 0.62 * (1. - ease((need - traits(id).rest_threshold) / 0.15));
    let leave = pause.half - age - early;
    let launch = Launch {
        age: 2.32 - leave,
        weight: calm,
    };
    let release = 1. - launch.rise();
    if (0.0..2.08).contains(&launch.age) {
        look.launch = launch;
    }
    let down = descend * release * calm;
    let mut center = p.center.lerp(anchor, down);
    // Advance into the glide as the belly clears. Let the route catch
    // up over the next few centimetres rather than snapping back to it.
    let travel = (center - anchor).dot(forward).max(0.);
    let (lead, rate) = launch.push();
    let scale = p.size * calm;
    let u = (travel / 0.108).min(1.);
    let remaining = 1. - ease(u);
    let fade = ((pause.half + 1.25 - age) / 1.1).clamp(0., 1.);
    let carry = remaining * ease(fade);
    center = center + forward * (lead * scale * carry);
    let axis = p.forward.lerp(forward, down).unit();
    p.center = center;
    p.forward = axis;
    let glide = p.speed * (1. - down);
    let decay =
        6. * u * (1. - u) * glide / 0.108 * ease(fade) + remaining * 6. * fade * (1. - fade) / 1.1;
    p.speed = (glide + scale * (rate * carry - lead * decay)).max(0.);
    p.trim *= 1. - down;
    look.grounded = down;
    look.interest *= 1. - down;
    look.verify *= 1. - down;
    look.yaw *= 1. - down;
    // The travelling launch strokes replace this low-amplitude ripple
    // at the rim until the ordinary swimming rhythm has resumed.
    for (j, power) in p.power.iter_mut().enumerate() {
        let delay = j as f32 * 0.14;
        let quiet = ease((age + pause.half - delay) / 1.15) * ease((leave + delay - 0.91) / 1.24);
        *power += (0.022 - *power) * quiet * calm;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::alarm::origin;
    use crate::life::{Alarms, Spine, attention::sample, margins};

    #[test]
    fn each_launch_press_adds_travel_after_the_rim_lifts() {
        let push = |age| Launch { age, weight: 1. }.push();
        assert_eq!(push(0.50), (0., 0.));
        assert!(push(0.86).1 > 0.03 && push(1.16).1 < 0.01);
        assert!(push(1.54).1 > 0.02 && push(2.).1 == 0.);
        for tick in 1..=200 {
            let t = tick as f32 * 0.01;
            let speed = (push(t + 0.001).0 - push(t - 0.001).0) / 0.002;
            assert!((speed - push(t).1).abs() < 0.0002);
        }
    }

    #[test]
    fn a_tired_swimmer_stops_on_sand_then_starts_the_front_stroke_before_lifting() {
        let middle = gait::pause(0, 18.).middle;
        let (still, look) = sample(0, middle);
        assert_eq!(look.grounded, 1.);
        assert_eq!(still.speed, 0.);
        assert_eq!(sample(0, middle - 0.5).0.center, still.center);
        let spine = Spine::trunk(0, &still, look);
        assert!((0.0..0.003).contains(&margins(&still, &spine).0));
        assert!(spine.axis(0.17).0.1 > 0.016);
        let (push, look) = sample(0, middle + 0.40);
        assert!(look.grounded > 0.90);
        assert!(look.launch.rim(0.24, 1., 0.) > look.launch.rim(0.72, 1., 0.) + 0.35);
        assert!(push.center.1 - still.center.1 < 0.004);
        let (rising, look) = sample(0, middle + 1.65);
        assert!(look.grounded < 0.1 && rising.center.1 > still.center.1 + 0.025);
        let dx = V(
            rising.center.0 - still.center.0,
            0.,
            rising.center.2 - still.center.2,
        );
        assert!(dx.dot(V(still.forward.0, 0., still.forward.2)) > 0.012);
        assert!(activity(0, middle + 1.) > activity(0, middle - 3.));
        assert_eq!(sample(0, middle).0.center, still.center);
    }

    #[test]
    fn the_same_animal_can_hover_or_land_and_preferences_differ() {
        let mut stops = [0; 3];
        for (id, count) in stops.iter_mut().enumerate() {
            let mut t = 0.;
            for _ in 0..30 {
                let middle = gait::pause(id, t).middle;
                *count += usize::from(sample(id, middle).1.grounded == 1.);
                t = middle + 60.;
            }
        }
        assert!(stops[2] < stops[0] && stops[0] < stops[1], "{stops:?}");
        assert_eq!(sample(2, 11.).1.grounded, 0.);
        assert_eq!(sample(1, 29.).1.grounded, 1.);
    }

    #[test]
    fn a_close_tap_lifts_the_belly_before_the_escape() {
        let mut alarms = Alarms::default();
        let t = 18.6;
        let (resting, look) = alarms.pose(0, t);
        assert_eq!(look.grounded, 1.);
        let V(x, y, z) = resting.center;
        alarms.tap(origin(V(x, 0., z)), t);
        assert_eq!(alarms.pose(0, t).0.center, resting.center);
        let (lift, look) = alarms.pose(0, t + 0.35);
        assert!(look.grounded < 0.05 && lift.center.1 > y + 0.026);
        assert!((lift.center.0 - x).abs() < 0.012);
        assert!(alarms.pose(0, t + 1.8).0.center.0 > x + 0.07);
    }
}
