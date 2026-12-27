//! Reconstruct the last beats from their phase so that a snapshot or a pause
//! has exactly the same wake as swimming through that instant.
use super::{Alarms, Pose, Poses, SWIMMERS, Spine, TAU, V, gait};
use crate::abi::{SWIM_WAKES, WAKE_ARCS, Wake};
use gait::Steering;

const _: () = assert!(SWIMMERS == SWIM_WAKES && WAKE_ARCS == 2 * 2 * 2);
pub(super) const LIFETIME: f32 = 1.36;

fn ease(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Short waves are strongest where the moving lobes almost reach the air.
// Use depth relative to the animal, including its pitch during a dive.
fn response(p: &Pose, rise: f32) -> f32 {
    let size = p.center[3];
    let depth = -p.center[1] / size - rise;
    size * (1. - ease((depth - 0.036) / 0.064))
}

// Phase increases even while hovering. Bisect to adjacent floats so
// the same stroke always has the same world origin on subsequent frames.
fn stroke_time(
    alarms: &Alarms,
    index: usize,
    now: f32,
    u: f32,
    side: f32,
    phase: f32,
) -> Option<f32> {
    // Use the same bracket on every frame. Rounding near the crossing
    // can otherwise move a reconstructed stroke by a few microseconds.
    let mut hi = (0..=LIFETIME.ceil() as usize)
        .map(|i| now.ceil() - i as f32)
        .find(|&end| end > now - LIFETIME && alarms.wave_phase(index, end - 1., u, side) < phase)?;
    let mut lo = hi - 1.;
    for _ in 0..32 {
        let mid = 0.5 * (lo + hi);
        if mid == lo || mid == hi {
            break;
        }
        if alarms.wave_phase(index, mid, u, side) < phase {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (hi <= now && hi > now - LIFETIME).then_some(hi)
}

// A wave that has already left the body cannot be changed by a later
// turn or splash. Retain just the last two beats at each of four sites.
// Age, falloff and reach are still evaluated at the current frame time.
#[derive(Clone, Copy)]
struct Beat {
    phase: f32,
    time: f32,
    pose: Pose,
    look: super::attention::Look,
}

type Beats = [Option<Beat>; WAKE_ARCS];
#[derive(Default)]
pub struct WakeHistory([Beats; SWIMMERS]);

fn wake(
    alarms: &Alarms,
    index: usize,
    p: &Pose,
    spine: &Spine,
    now: f32,
    history: &mut Beats,
) -> Wake {
    let [x, _, z, size] = p.center;
    let (head, dir) = spine.axis(0.132);
    let forward = V(dir.0, 0., dir.2).unit();
    // The shader puts the bow 132 mm ahead of the wave origin.
    let origin = V(x, 0., z) + (V(head.0, 0., head.2) - forward * 0.132) * size;
    let speed = p.breathing[1];
    let bow = 0.037 * response(p, head.1) * ease(speed / 0.34);
    let mut out = Wake {
        body: [origin.0, origin.2, bow, 0.],
        axis: [forward.0, forward.2, size, 0.],
        ..Wake::default()
    };
    let mut reach: f32 = if bow > 0. { 0.34 } else { 0. };
    let mut count = 0;
    let mut slots = history.iter_mut();
    for side in [-1., 1.] {
        // The front and rear lobes rise in sequence. Match the travelling
        // phase in deform(), including the steering offset.
        for (along, span) in [(0.052, 0.074), (-0.059, 0.055)] {
            let u = (0.125 - along) * 3.3;
            let phase_now = p.breathing[0] - p.gaze[0] * u + Steering::from_pose(p).offset(u, side);
            let last = ((phase_now - 0.55) / TAU).floor() * TAU + 0.55;
            for phase in [last, last - TAU] {
                let slot = slots.next().unwrap();
                let beat = match *slot {
                    Some(b) if b.phase == phase && b.time <= now => b,
                    _ => {
                        let Some(time) = stroke_time(alarms, index, now, u, side, phase) else {
                            continue;
                        };
                        let (pose, look) = alarms.pose(index, time);
                        let b = Beat {
                            phase,
                            time,
                            pose,
                            look,
                        };
                        *slot = Some(b);
                        b
                    }
                };
                let age = now - beat.time;
                if age <= 0. || age >= LIFETIME {
                    continue;
                }
                let (past, look) = (beat.pose, beat.look);
                // Even a fully vertical segment cannot reach the active
                // wave layer from this depth.
                if -past.center[1] > size * (0.10 + along.abs()) {
                    continue;
                }
                let (point, dir) = Spine::trunk(index, &past, look).axis(along);
                let bank = Steering::from_pose(&past).bank();
                let coupling = response(&past, point.1 - side * span * bank.sin());
                if coupling == 0. {
                    continue;
                }
                let heading = V(dir.0, 0., dir.2).unit();
                let outward = heading.cross(V::UP) * side;
                let root = V(past.center[0], 0., past.center[2])
                    + (V(point.0, 0., point.2) + outward * (span * bank.cos())) * size;
                let drive = (past.breathing[1] / 0.36).min(1.);
                let ray = (outward - heading * (0.18 + 0.36 * drive)).unit();
                let fade = ease(age / 0.12) * (1. - ease((age - 0.38) / (LIFETIME - 0.38)));
                let amplitude =
                    coupling * 0.051 * gait::effort(&past, u, side) * fade / (1. + 0.73 * age);
                let radius = 0.35 * age;
                out.arcs[count] = [root.0, root.2, radius, amplitude];
                out.rays[count] = [ray.0, ray.2, (83. - 96. * along) / size, age];
                reach = reach.max((root - origin).len() + radius + 0.19);
                count += 1;
            }
        }
    }
    out.body[3] = reach * reach;
    out.axis[3] = count as f32;
    out
}

impl WakeHistory {
    pub fn sample(&mut self, alarms: &Alarms, poses: &Poses, t: f32) -> [Wake; SWIM_WAKES] {
        std::array::from_fn(|i| {
            wake(
                alarms,
                i,
                &poses.animals[i],
                &poses.joints[i],
                t,
                &mut self.0[i],
            )
        })
    }
}

#[cfg(test)]
impl Alarms {
    pub fn wakes(&self, poses: &Poses, t: f32) -> [Wake; SWIM_WAKES] {
        WakeHistory::default().sample(self, poses, t)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::swimmer;

    #[test]
    fn reusing_beats_matches_reconstruction_across_a_splash_and_pause() {
        let mut history = WakeHistory::default();
        let mut alarms = Alarms::default();
        let mut poses = Poses::default();
        for j in 0..240 {
            let t = 4. + j as f32 / 30.;
            alarms.sample(&mut poses, t);
            if j == 70 {
                let [x, _, z, _] = poses.animals[0].center;
                alarms.tap(V(x + 0.1, 0., z), t);
            }
            let expected = alarms.wakes(&poses, t);
            assert_eq!(history.sample(&alarms, &poses, t), expected);
            assert_eq!(history.sample(&alarms, &poses, t), expected);
        }
    }

    #[test]
    fn all_swimmers_leave_arcs_then_the_water_settles() {
        for index in 0..SWIMMERS {
            let (mut shallow, mut lingering, mut still) = (false, false, false);
            for sample in 0..1800 {
                let t = sample as f32 * 0.05;
                let (pose, look) = Alarms::default().pose(index, t);
                let w = wake(
                    &Alarms::default(),
                    index,
                    &pose,
                    &Spine::new(index, t, &pose, look),
                    t,
                    &mut Beats::default(),
                );
                let count = w.axis[3] as usize;
                assert!(count <= WAKE_ARCS);
                shallow |= pose.center[1] > -0.05 && w.body[2] > 0.005 && count >= 4;
                lingering |= pose.center[1] < -0.1 && w.body[2] == 0. && count > 0;
                still |= pose.center[1] < -0.11 && count == 0 && w.body[3] == 0.;
                for (arc, ray) in w.arcs.iter().zip(w.rays).take(count) {
                    assert!(arc[3].is_finite() && arc[3] >= 0.);
                    assert!((ray[0].hypot(ray[1]) - 1.).abs() < 1e-5);
                    let distance = (arc[0] - w.body[0]).hypot(arc[1] - w.body[1]);
                    assert!(distance + arc[2] + 0.18 <= w.body[3].sqrt());
                }
            }
            assert!(
                shallow && lingering && still,
                "swimmer {index}: {shallow} {lingering} {still}"
            );
        }
    }

    #[test]
    fn coasting_keeps_the_bow_wave_but_quiets_the_side_arcs() {
        let sample = |t| {
            let p = swimmer(0, t);
            let w = wake(
                &Alarms::default(),
                0,
                &p,
                &Spine::new(0, t, &p, Default::default()),
                t,
                &mut Beats::default(),
            );
            let strength = w.arcs.iter().map(|a| a[3]).sum::<f32>();
            (w.body[2], strength)
        };
        let (bow, active) = sample(7.);
        let (gliding, faint) = sample(9.25);
        assert!(gliding > 0.02 && gliding > 0.8 * bow);
        assert!(faint < active * 0.5, "{faint} vs {active}");
    }

    #[test]
    fn recent_arcs_follow_the_loaded_side_during_the_tight_turn() {
        let t = 4.95;
        let p = swimmer(0, t);
        let w = wake(
            &Alarms::default(),
            0,
            &p,
            &Spine::new(0, t, &p, Default::default()),
            t,
            &mut Beats::default(),
        );
        let mut inner = 0.;
        let mut outer = 0.;
        for (arc, ray) in w.arcs.iter().zip(w.rays).take(w.axis[3] as usize) {
            let age = ray[3];
            if age > 0.95 {
                continue;
            }
            // Classify by the heading when each wave was emitted.
            let [x, _, z, _] = swimmer(0, t - age).attitude;
            if (ray[1] * x - ray[0] * z) * p.gaze[1] > 0. {
                inner += arc[3];
            } else {
                outer += arc[3];
            }
        }
        assert!(outer > 0.02 && outer > 4. * inner, "{outer} vs {inner}");
    }

    #[test]
    fn a_turn_leaves_previous_strokes_in_world_space() {
        let at = |t| {
            let p = swimmer(0, t);
            wake(
                &Alarms::default(),
                0,
                &p,
                &Spine::new(0, t, &p, Default::default()),
                t,
                &mut Beats::default(),
            )
        };
        let a = at(4.55);
        let b = at(4.75);
        assert_ne!(a.axis[0], b.axis[0]);
        let mut matched = 0;
        for arc in a.arcs.iter().take(a.axis[3] as usize) {
            if let Some(next) = b.arcs.iter().find(|other| other[..2] == arc[..2]) {
                assert!((next[2] - arc[2] - 0.35 * 0.2).abs() < 1e-5);
                matched += 1;
            }
        }
        assert!(matched >= 4);
        assert_eq!(a, at(4.55));
    }
}
