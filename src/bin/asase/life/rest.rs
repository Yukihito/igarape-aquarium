//! A speculative pause on sand. All decisions use route time and a
//! bounded history so pause, replay and the specimen viewer agree.
use super::{
    Pose, V,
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
    let [x, _, z, size] = anchor.center;
    let [a, _, b, _] = anchor.attitude;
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

pub(super) fn apply(id: usize, t: f32, calm: f32, drive: f32, p: &mut Pose, look: &mut Look) {
    // Vary thrust most in straight swimming. Keep the launch and strong
    // steering strokes, and leave the travelling wave clock intact.
    let cruise = calm * (1. - p.gaze[2]) * (1. - p.gaze[1].abs());
    for power in &mut p.pelvic {
        *power *= 1. + (drive - 0.56) * 0.52 * cruise;
    }
    let pause = gait::pause(id, t);
    let age = t - pause.middle;
    if age.abs() >= pause.half || calm == 0. {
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
    let release = ease((leave - 0.48) / 1.34);
    let down = descend * release * calm;
    let [x, y, z, _] = p.center;
    let [a, b, c, _] = p.attitude;
    let center = V(x, y, z).lerp(anchor, down);
    let axis = V(a, b, c).lerp(forward, down).unit();
    p.center[..3].copy_from_slice(&[center.0, center.1, center.2]);
    p.attitude[..3].copy_from_slice(&[axis.0, axis.1, axis.2]);
    p.breathing[1] *= 1. - down;
    p.breathing[3] *= 1. - down;
    look.grounded = down;
    look.interest *= 1. - down;
    look.yaw *= 1. - down;
    // Let the very last beat pass, and start the next stroke at the
    // front before the belly lifts. A faint ripple remains at the rim.
    for (j, power) in p.pelvic.iter_mut().enumerate() {
        let delay = j as f32 * 0.14;
        let quiet = ease((age + pause.half - delay) / 1.15) * ease((leave + delay - 0.91) / 1.24);
        let lift = ease((2.16 - leave - delay) / 0.48) * ease((leave + delay - 0.65) / 1.03);
        *power += ((0.022 - *power) * quiet + 0.21 * lift) * calm;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{Alarms, Spine, attention::sample, margins};

    #[test]
    fn a_tired_swimmer_stops_on_sand_then_starts_the_front_stroke_before_lifting() {
        let middle = gait::pause(0, 18.).middle;
        let (still, look) = sample(0, middle);
        assert_eq!(look.grounded, 1.);
        assert_eq!(still.breathing[1], 0.);
        assert_eq!(sample(0, middle - 0.5).0.center, still.center);
        let spine = Spine::trunk(0, &still, look);
        assert!((0.0..0.003).contains(&margins(&still, &spine).0));
        assert!(spine.axis(0.17).0.1 > 0.016);
        let (push, look) = sample(0, middle + 0.40);
        assert!(look.grounded > 0.90);
        assert!(push.pelvic[0] > push.pelvic[3] + 0.08);
        let (rising, look) = sample(0, middle + 1.65);
        assert!(look.grounded < 0.1 && rising.center[1] > still.center[1] + 0.025);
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
        let [x, y, z, _] = resting.center;
        alarms.tap(V(x, 0., z), t);
        assert_eq!(alarms.pose(0, t).0.center, resting.center);
        let (lift, look) = alarms.pose(0, t + 0.35);
        assert!(look.grounded < 0.05 && lift.center[1] > y + 0.026);
        assert!((lift.center[0] - x).abs() < 0.012);
        assert!(alarms.pose(0, t + 1.8).0.center[0] > x + 0.07);
    }
}
