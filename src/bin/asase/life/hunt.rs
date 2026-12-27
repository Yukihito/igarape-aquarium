//! A small soft swimmer crosses the patrol. The crossing is staged, but
//! capture depends on where the prey is relative to the two moving hooks.
//! Reconstruct a pass from its intercept time even on a seek or past wake.
use super::{
    Pose, Spine, V,
    attention::{self, Look},
    gait::{self, ease},
    height, swimmer,
};
mod prey;
pub(super) use prey::Prey;

// Rigid extension of the first trunk segment, including roll (deform()).
struct Head {
    origin: V,
    forward: V,
    up: V,
    side: V,
    size: f32,
}

impl Head {
    fn new(p: &Pose, spine: &Spine) -> Self {
        let [x, y, z, size] = p.center;
        let (head, forward) = spine.axis(0.123);
        let lateral = forward.cross(V::UP).unit();
        let (s, c) = gait::Steering::from_pose(p).bank().sin_cos();
        let up = lateral.cross(forward) * c + lateral * s;
        Self {
            origin: V(x, y, z) + (head - forward * 0.123) * size,
            forward,
            up,
            side: forward.cross(up),
            size,
        }
    }

    fn at(&self, local: V) -> V {
        self.origin + (self.forward * local.0 + self.up * local.1 + self.side * local.2) * self.size
    }
}

struct Pass {
    id: usize,
    at: f32,
    crossing: V,
    forward: V,
    inward: V,
    side: f32,
    depth: f32,
    speed: f32,
    dodge: f32,
    size: f32,
}

impl Pass {
    fn near(id: usize, time: f32) -> Option<Self> {
        // Two deep stretches per circuit. Never hunt on the shoal or
        // during a sand rest. Vary timing and reaction between passes.
        let period = gait::period(id);
        let windows = [[26.2, 46.1], [6.3, 18.6], [40.1, 51.2]][id];
        for (j, window) in windows.into_iter().enumerate() {
            let lap = ((time - window) / period).round();
            let seed = lap * 2.39 + id as f32 * 1.65 + j as f32 * 2.13;
            let at = window + period * lap + 0.74 * seed.sin();
            if !(-4.2..3.2).contains(&(time - at)) {
                continue;
            }
            let p = swimmer(id, at);
            let head = Head::new(&p, &Spine::trunk(id, &p, Look::default()));
            let side = (0.68 * seed).cos().signum();
            let inward = head.forward.cross(V::UP).unit() * side;
            let depth = 0.009 + 0.006 * (1.31 * seed).sin();
            let crossing = head.at(V(0.190, -0.027, 0.))
                + (head.forward * 0.053 + inward * (0.036 + 0.014 * seed.sin()) - V::UP * depth)
                    * head.size;
            // Leave space for the approach and the underside of the arms.
            if crossing.1 > -0.087 || crossing.1 - height(crossing.0, crossing.2) < 0.055 {
                continue;
            }
            return Some(Self {
                id,
                at,
                crossing,
                forward: head.forward,
                inward,
                side,
                depth,
                speed: 0.053 + 0.014 * (2.3 * seed).cos(),
                dodge: ease((seed.sin() - 0.32) / 0.58),
                size: head.size,
            });
        }
        None
    }

    // The path is in world space. Come out of the sand, undulate across
    // the line of travel and dive back out of sight if the catch fails.
    fn free(&self, age: f32, alarm: f32) -> V {
        let dart = self.dodge * ease((age + 0.21) / 0.32);
        let flee = ease((age - alarm) / 0.43);
        let run = ease(age / 0.54);
        let drift = (age * self.speed / 0.16).tanh();
        let side = -0.16 * drift - 0.063 * dart - 0.067 * run;
        let along = 0.011 * (age * 3.8).sin() + 0.036 * run + 0.053 * flee;
        let mut q = self.crossing + (self.inward * side + self.forward * along) * self.size;
        let bed = height(q.0, q.2);
        let y = self.crossing.1 + 0.008 * (age * 5.2).sin() - 0.041 * dart - 0.045 * flee;
        let rise = ease((age + 4.2) / 2.15) * ease((3.2 - age) / 2.38);
        q.1 = bed - 0.023 + (y.max(bed + 0.012) - bed + 0.023) * rise;
        q
    }

    // Acquire only a visible target ahead of the eyes. Sample at fixed
    // times relative to the crossing so playback cadence cannot change it.
    fn sighting(&self) -> Option<f32> {
        [-2.1, -1.8, -1.5, -1.2, -0.9].into_iter().find(|&age| {
            let q = self.free(age, f32::INFINITY);
            let d = attention::bearing(&swimmer(self.id, self.at + age), q);
            let range = d.len();
            d.0 > 0.32 * range && range < 0.53 && d.1.abs() < 0.18 && q.1 > height(q.0, q.2) + 0.006
        })
    }

    fn stalk(&self, age: f32, strength: f32, p: &mut Pose, look: &mut Look) {
        // Track the crossing with the head, then commit to the predicted
        // intercept. An evasive dart in the last fraction can beat the arms.
        let [x, _, z, r] = p.center;
        let target = self.free(age, f32::INFINITY);
        let d = attention::bearing(p, target);
        let aim = ease((age + 1.95) / 0.85) * ease((0.82 - age) / 0.72) * strength;
        let lock = ease((age + 0.78) / 0.64);
        let yaw = 0.38 * (d.2 / d.0.max(0.095)).tanh();
        look.yaw += aim * (yaw + (0.10 * self.side - yaw) * lock);
        look.dip += aim * (0.042 + 0.018 * lock);
        look.side += ((d.2 / 0.063).tanh() - look.side) * strength;
        look.interest += aim;
        look.reach = ease((age + 0.95) / 0.56) * ease((0.24 - age) / 0.33) * strength;
        look.grasp = ease((age + 0.15) / 0.34) * ease((1.22 - age) / 0.39) * strength;
        let align = ease((age + 1.48) / 1.29) * ease((1.28 - age) / 1.17);
        let burst = ease((age + 0.57) / 0.59) * ease((1.74 - age) / 1.59);
        let hold = ease((age + 1.75) / 0.98) * ease((-age) / 0.62);
        let f = V(p.attitude[0], 0., p.attitude[2]).unit();
        let shift = (self.inward * (0.024 * align) - V::UP * (self.depth * align)
            + f * (0.053 * burst - 0.019 * hold))
            * (strength * r);
        p.center[0] = x + shift.0;
        p.center[1] += shift.1;
        p.center[2] = z + shift.2;
        p.breathing[1] += strength
            * (0.175 * ease((age + 0.63) / 0.36) * ease((0.10 - age) / 0.37) - 0.028 * hold);
        p.breathing[3] += strength * (0.33 * look.side * hold - 0.18 * self.side * align);
        for (j, power) in p.pelvic.iter_mut().enumerate() {
            let a = age - 0.19 * j as f32;
            let beat = ease((a + 0.94) / 0.36) * ease((0.08 - a) / 0.54);
            let quiet = 0.48 * hold + 0.60 * ease(a / 0.35) * ease((1.61 - a) / 0.93);
            *power *= 1. - strength * quiet;
            *power += (1.08 - *power) * strength * beat;
        }
    }

    // Evaluate the same closing instant for snapshots and all frame rates.
    fn caught(&self) -> bool {
        let mut p = swimmer(self.id, self.at);
        let mut look = Look::default();
        self.stalk(0., 1., &mut p, &mut look);
        let spine = Spine::new(self.id, self.at, &p, look);
        let head = Head::new(&p, &spine);
        let [left, right] = spine.hooks();
        let d = (self.free(0., f32::INFINITY) - head.at((left + right) * 0.5)) / head.size;
        // The soft swimmer lies crosswise, just inside the distal hooks.
        (-0.018..0.006).contains(&d.dot(head.forward))
            && (-0.004..0.016).contains(&d.dot(head.up))
            && d.dot(head.side).abs() < 0.017
    }
}

pub(super) fn observe(
    id: usize,
    t: f32,
    shift: f32,
    calm: f32,
    flights: [Option<f32>; 2],
) -> (Pose, Look) {
    let time = t + shift;
    let Some(pass) = Pass::near(id, time) else {
        return attention::observe(id, t, shift, calm);
    };
    let age = time - pass.at;
    let alarm = flights
        .into_iter()
        .flatten()
        .map(|start| start - pass.at)
        .find(|a| (-3.6..=0.).contains(a))
        .unwrap_or(f32::INFINITY);
    let seen = pass.sighting();
    let active = seen.map_or(0., |start| ease((age - start) / 0.32))
        * ease((2.0 - age) / 0.25)
        * (1. - ease((age - alarm) / 0.24));
    let (mut p, mut look) = attention::observe(id, t, shift, calm * (1. - active));
    let caught = age >= 0. && seen.is_some() && alarm.is_infinite() && pass.caught();
    if active > 0. {
        pass.stalk(age, active, &mut p, &mut look);
        if caught {
            look.draw = prey::draw(age, pass.side);
        } else if age > 0. {
            look.grasp *= ease((0.45 - age) / 0.36);
        }
    }
    look.prey = if caught {
        Prey::Held {
            age,
            hit: pass.free(0., alarm),
            heading: (pass.free(0.015, alarm) - pass.free(-0.015, alarm)).unit(),
            tail_side: pass.side,
        }
    } else {
        Prey::Swimming(
            pass.free(age, alarm),
            (pass.free(age + 0.015, alarm) - pass.free(age - 0.015, alarm)).unit(),
        )
    };
    (p, look)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{Alarms, Poses};

    #[test]
    fn intercept_and_transfer_follow_the_animated_hooks_and_mouth() {
        let alarms = Alarms::default();
        let pass = Pass::near(0, 26.).unwrap();
        let at = pass.at;
        assert!(pass.sighting().is_some() && pass.caught());
        let (p, look) = alarms.pose(0, at - 0.38);
        assert!(look.reach > 0.9 && p.breathing[1] > swimmer(0, at - 0.38).breathing[1]);
        let mut state = Poses::default();
        alarms.sample(&mut state, at + 0.20);
        let [x, y, z, feed] = state.prey.center;
        assert!((0.25..0.30).contains(&feed));
        let head = Head::new(&state.animals[0], &state.joints[0]);
        let [a, b] = state.joints[0].hooks();
        assert!((V(x, y, z) - head.at((a + b) * 0.5)).len() < 0.0051);
        alarms.sample(&mut state, at + 0.8675);
        let [x, y, z, feed] = state.prey.center;
        assert!((feed - 1.565).abs() < 0.001);
        let head = Head::new(&state.animals[0], &state.joints[0]);
        let (s, c) = state.prey.pelvic[0].sin_cos();
        let (u, v) = state.prey.gaze[0].sin_cos();
        let tip = V(x, y, z) - V(c * v, u, s * v) * 0.017;
        assert!((tip - head.at(V(0.123, -0.0206, 0.))).len() < 1e-5);
        alarms.sample(&mut state, at + 1.2);
        assert!(state.prey.center[3] < 0.);
        alarms.sample(&mut state, at + 0.8675);
        assert_eq!(state.prey.center, [x, y, z, feed]);
    }

    #[test]
    fn tracking_requires_sight_and_a_dodge_beats_the_hooks() {
        let mut pass = Pass::near(0, 46.7).unwrap();
        assert!(pass.sighting().is_some() && !pass.caught());
        let alarms = Alarms::default();
        let missed = alarms.pose(0, pass.at + 0.55).1;
        assert!(matches!(missed.prey, Prey::Swimming(..)));
        assert_eq!((missed.draw, missed.grasp), ([0.; 2], 0.));
        pass.crossing = pass.crossing - pass.forward * 1.2;
        assert!(pass.sighting().is_none());
    }

    #[test]
    fn a_nearby_wave_breaks_off_pursuit() {
        let mut alarms = Alarms::default();
        let [x, _, z, _] = alarms.pose(0, 25.55).0.center;
        alarms.tap(V(x, 0., z), 25.55);
        let look = alarms.pose(0, 26.1).1;
        assert!(look.veer.abs() > 0.01);
        assert_eq!((look.grasp, look.draw), (0., [0.; 2]));
        assert!(matches!(look.prey, Prey::Swimming(..)));
    }

    #[test]
    fn each_hollow_allows_both_outcomes_with_room_to_turn() {
        for id in 0..3 {
            let mut counts = [0; 2];
            let mut last = None;
            for i in 0..360 {
                let Some(pass) = Pass::near(id, i as f32) else {
                    continue;
                };
                if last == Some(pass.at) || pass.sighting().is_none() {
                    continue;
                }
                last = Some(pass.at);
                counts[pass.caught() as usize] += 1;
                for j in -10..=10 {
                    let t = pass.at + j as f32 * 0.2;
                    let (p, look) = observe(id, t, 0., 1., [None; 2]);
                    let (bed, water) = crate::life::margins(&p, &Spine::trunk(id, &p, look));
                    assert!(bed > 0. && water > 0., "{id} at {t}");
                }
            }
            assert!(counts.iter().all(|&n| n > 0), "{id}: {counts:?}");
        }
    }
}
