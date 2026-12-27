//! Reconstruct the last beats analytically so that a snapshot or a pause
//! has exactly the same wake as swimming through that instant.
use super::{Pose, Poses, SWIMMERS, Spine, TAU, V, beat, beat_rate, swimmer};
use crate::abi::{SWIM_WAKES, WAKE_ARCS, Wake};

const _: () = assert!(SWIMMERS == SWIM_WAKES && WAKE_ARCS == 2 * 2 * 2);
const LIFETIME: f32 = 1.36;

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

// The rate modulation in beat() is small enough for a few corrections
// to recover the time of a particular upstroke to sub-frame precision.
fn stroke_time(phase: f32, i: f32) -> f32 {
    let rate = beat_rate(i);
    let mut t = phase / rate;
    for _ in 0..4 {
        t += (phase - beat(t, i)) / rate;
    }
    t
}

fn wake(index: usize, p: &Pose, spine: &Spine, now: f32) -> Wake {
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
    for side in [-1., 1.] {
        // The front and rear lobes rise in sequence. Match the travelling
        // phase in deform(), including the small left/right offset.
        for (along, span) in [(0.052, 0.074), (-0.059, 0.055)] {
            let lag = 7.8 * (0.125 - along) * 3.3 - 0.36 * side + 0.55;
            let last = ((p.breathing[0] - lag) / TAU).floor() * TAU + lag;
            for phase in [last, last - TAU] {
                let time = stroke_time(phase, index as f32);
                let age = now - time;
                if age <= 0. || age >= LIFETIME {
                    continue;
                }
                let past = swimmer(index, time);
                // Even a fully vertical segment cannot reach the active
                // wave layer from this depth.
                if -past.center[1] > size * (0.10 + along.abs()) {
                    continue;
                }
                let (point, dir) = Spine::new(index, time, &past).axis(along);
                let coupling = response(&past, point.1);
                if coupling == 0. {
                    continue;
                }
                let heading = V(dir.0, 0., dir.2).unit();
                let outward = heading.cross(V::UP) * side;
                let root = V(past.center[0], 0., past.center[2])
                    + (V(point.0, 0., point.2) + outward * span) * size;
                let drive = (past.breathing[1] / 0.36).min(1.);
                let ray = (outward - heading * (0.18 + 0.36 * drive)).unit();
                let fade = ease(age / 0.12) * (1. - ease((age - 0.38) / (LIFETIME - 0.38)));
                let amplitude = coupling * (0.022 + 0.026 * drive) * fade / (1. + 0.73 * age);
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

pub fn wakes(poses: &Poses, t: f32) -> [Wake; SWIM_WAKES] {
    std::array::from_fn(|i| wake(i, &poses.animals[i], &poses.joints[i], t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_swimmers_leave_arcs_then_the_water_settles() {
        for index in 0..SWIMMERS {
            let (mut shallow, mut lingering, mut still) = (false, false, false);
            for sample in 0..1800 {
                let t = sample as f32 * 0.05;
                let pose = swimmer(index, t);
                let w = wake(index, &pose, &Spine::new(index, t, &pose), t);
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
    fn a_turn_leaves_previous_strokes_in_world_space() {
        let at = |t| {
            let p = swimmer(0, t);
            wake(0, &p, &Spine::new(0, t, &p), t)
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
