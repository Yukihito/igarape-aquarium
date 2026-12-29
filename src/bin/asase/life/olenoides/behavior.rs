//! Reconstructed postures, not a claim about the timing of fossil behaviour.
//! All clocks are sampled analytically so a pause or a seek cannot change a step.
use super::{V, ease};
use crate::{
    life::crawler_path,
    street::{flooded, height},
};

#[derive(Clone, Copy, Default)]
pub(in crate::life) struct Startle {
    onset: f32,
    power: f32,
    prior: Drift,
    extra_hold: f32,
}
const BRAKE: f32 = 0.09;
const FIRST_STEP: f32 = 3.95;
const RAMP: f32 = 1.65;

// After the cautious first strides, rejoin the shared route gradually.
// Keep this separate from the reflex so another wave can still be felt.
#[derive(Clone, Copy, Default)]
struct Drift {
    start: f32,
    delay: f32,
}
impl Drift {
    fn remaining(self, t: f32) -> f32 {
        // The maximum derivative of smoothstep is 1.5. Even repeated
        // holds cannot demand more than half an extra stride per stride.
        self.delay * (1. - ease((t - self.start) / (1. + 3. * self.delay)))
    }
}

impl Startle {
    fn recovering(self, t: f32) -> bool {
        self.power > 0. && t >= self.onset && t < self.restart() + RAMP + 0.15
    }

    fn start(&mut self, t: f32, onset: f32, power: f32) {
        // When two cues race, the first to arrive wins.
        if self.power > 0. && t < self.onset && onset >= self.onset {
            return;
        }
        *self = Self {
            prior: if t < self.onset {
                self.prior
            } else {
                self.drift()
            },
            onset,
            power,
            extra_hold: 0.,
        };
    }

    // Use the same expanding front as the surface and swimmer responses.
    // Check only at emission. Do not retrigger during recovery.
    pub(in crate::life) fn listen(
        &mut self,
        id: usize,
        source: V,
        time: f32,
        strength: f32,
        range: f32,
        radius: fn(f32) -> f32,
    ) {
        if strength < 0.35 || self.recovering(time) {
            return;
        }
        for tick in 0..=48 {
            let delay = tick as f32 / 30.;
            let r = radius(delay);
            if r > range {
                break;
            }
            let p = crawler_path(id, self.clock(time + delay)).0;
            let distance = (p - source).len();
            if distance > range + 0.08 {
                break;
            }
            if distance > r + 0.024 {
                continue;
            }
            let depth = -height(p.0, p.2);
            let power = strength * (1. - ease(distance / range)) * (1. - 0.24 * ease(depth / 0.23));
            let onset = time + delay + 0.073 + 0.013 * (id % 4) as f32;
            if power > 0.35
                && (0..=16).all(|j| {
                    let q = source.lerp(p, j as f32 / 16.);
                    flooded(q.0, q.2)
                })
            {
                self.start(time, onset, ease((power - 0.35) / 0.48));
            }
            break;
        }
    }

    pub(in crate::life) fn point(self, id: usize, t: f32) -> V {
        crawler_path(id, self.clock(t)).0
    }

    // Motion is no longer informative after braking. A new sighting
    // requires a measurable displacement again, even during recovery.
    pub(in crate::life) fn still_since(self, t: f32) -> Option<f32> {
        let stop = self.onset + BRAKE;
        (self.power > 0. && t >= stop && t < self.restart()).then_some(stop)
    }

    // If a weak freeze ends during an inspection, don't snap the
    // swimmer back onto a target it has already abandoned.
    pub(in crate::life) fn lost_motion(self, start: f32, t: f32) -> f32 {
        let stop = self.onset + BRAKE;
        if self.power > 0. && start < stop {
            (t - stop).max(0.)
        } else {
            0.
        }
    }

    pub(in crate::life) fn passing(&mut self, t: f32, threat: f32, nearby: bool) {
        if self.recovering(t) {
            // Delay only the release, never rewind a tentatively extended antenna.
            // Contact with a passing body can also prolong a player's ripple.
            if nearby && self.release_age(t) < 1.6 {
                self.extra_hold = self.extra_hold.max(t - self.onset - 0.69 * self.tempo());
            }
            return;
        }
        if threat > 0. {
            self.start(t, t + 0.085, threat);
        }
    }

    fn release_age(self, t: f32) -> f32 {
        (t - self.onset - self.extra_hold) / self.tempo()
    }

    pub(super) fn exhibit() -> Self {
        Self {
            extra_hold: 0.,
            prior: Drift::default(),
            onset: 9.,
            power: 1.,
        }
    }

    fn tempo(self) -> f32 {
        0.36 + 0.64 * self.power
    }

    fn restart(self) -> f32 {
        self.onset + self.extra_hold + FIRST_STEP * self.tempo()
    }

    fn drift(self) -> Drift {
        if self.power == 0. {
            return Drift::default();
        }
        let stopped = self.onset + 0.5 * BRAKE;
        Drift {
            start: self.restart() + RAMP,
            delay: self.prior.remaining(stopped) + (self.restart() - stopped) + 0.5 * RAMP,
        }
    }

    // Integral of smoothstep. Scale travel and the leg cycle together:
    // a planted claw must not slide while the body slows or starts again.
    pub(in crate::life) fn clock(self, t: f32) -> f32 {
        if self.power == 0. {
            return t;
        }
        let age = t - self.onset;
        if age < 0. {
            return t - self.prior.remaining(t);
        }
        if t >= self.restart() + RAMP {
            return t - self.drift().remaining(t);
        }
        let travel = |u: f32| u * u * u * (1. - 0.5 * u);
        let brake = age.min(BRAKE);
        let coast = brake - BRAKE * travel(brake / BRAKE);
        let resume = RAMP * travel(((t - self.restart()) / RAMP).max(0.));
        // Even a faint, above-threshold disturbance arrests the gait.
        // Sample the same instant throughout the hold, including any prior drift.
        let stopped = self.onset + coast;
        stopped - self.prior.remaining(stopped) + resume
    }

    fn guard(self) -> f32 {
        // Only a more immediate threat merits a second, visible response.
        ease((self.power - 0.32) / 0.68)
    }

    pub(super) fn curl(self, t: f32) -> f32 {
        let age = t - self.onset;
        let u = self.release_age(t);
        // Ease the load off the middle legs, then uncurl as the other
        // pairs find their footing. Remain still briefly after settling.
        let release = 0.22 * ease((u - 2.04) / 0.50) + 0.78 * ease((u - 2.68) / 1.00);
        self.guard() * ease((age - 0.155) / 0.345) * (1. - release)
    }

    // One anterior antenna tests the water, pauses, then the other joins.
    // Blend the excursion back into normal sweeping on the first stride.
    pub(super) fn check(self, t: f32, j: usize) -> f32 {
        if self.power == 0. || j >= 2 {
            return 0.;
        }
        let u = self.release_age(t);
        let reach = if j == 1 {
            0.42 * ease((u - 1.61) / 0.42) + 0.58 * ease((u - 2.34) / 0.78)
        } else {
            0.27 * ease((u - 2.06) / 0.40) + 0.60 * ease((u - 2.57) / 0.96)
        };
        (0.45 + 0.55 * self.power) * reach * (1. - ease((u - 3.55) / 1.18))
    }

    pub(super) fn tuck(self, t: f32, slot: usize) -> f32 {
        let pair = slot / 2;
        // Keep three pairs braced. Front legs withdraw first and
        // cautiously find support again before travel resumes.
        if matches!(pair, 4 | 7 | 10) {
            return 0.;
        }
        let offset = 0.15 + pair as f32 * 0.006 + 0.028 * (slot % 2) as f32;
        let age = t - self.onset;
        let support = 2.26 + 0.035 * pair as f32 + 0.092 * (slot % 2) as f32;
        let release = ease((self.release_age(t) - support) / 0.79);
        self.guard() * ease((age - offset) / 0.30) * (1. - release)
    }
}

#[derive(Default)]
pub(super) struct Posture {
    pub probe: f32,
    pub raise: f32,
    pub curl: f32,
}

impl Posture {
    pub fn new(id: usize, t: f32, pace: f32, curl: f32) -> Self {
        // Investigate in the slow part of a foraging bout. The antennae
        // touch down on different beats, with a smaller second head dip.
        let phase = t * 3.31 + id as f32 * 4.23;
        let probe = ease((0.77 - pace) / 0.65) * (0.60 + 0.40 * phase.sin());
        Self {
            probe,
            raise: 0.,
            curl,
        }
    }

    pub fn ahead(&mut self, x: f32, z: f32, h: f32) {
        // The sensory field reaches beyond the leading edge (about 40 mm).
        let reach = ease((x - 39.) / 16.) * ease((81. - x) / 18.);
        let near = reach * ease((27. - z.abs()) / 18.) * ease(h / 4.);
        self.raise = self.raise.max(near);
    }

    pub fn adjust(&mut self, profile: &mut [f32], station: impl Fn(usize) -> f32) {
        self.probe *= 1. - self.raise;
        for (i, h) in profile.iter_mut().enumerate() {
            let x = station(i) / 39.;
            let front = x.max(0.).powi(2);
            // Unload the head and tail over a high crest. Don't drive
            // the mouth through a stone when probing or taking cover.
            let free = 1. - ease((*h - 0.3) / 3.);
            *h += front * (self.raise * 2.9 - self.probe * 2.30 * free) * (1. - self.curl);
            *h += self.curl * (1.16 * (1. - x * x) - 1.78 * x * x * free);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::Alarms;
    #[test]
    fn only_a_near_wet_impulse_can_interrupt_a_stride() {
        let t = 1.5;
        let at = crawler_path(0, t).0;
        let mut alarm = Alarms::default();
        alarm.step(at, t, 0.2);
        assert_eq!(alarm.crawlers[0].power, 0.);
        alarm.tap(at, t);
        let a = alarm.crawlers[0];
        assert!(a.onset > t && a.power > 0.9);
        assert_eq!(a.curl(t), 0.);
        assert_eq!(alarm.crawlers[6].power, 0.);
        alarm.tap(at, t + 0.45);
        assert_eq!(a.onset, alarm.crawlers[0].onset);
        let mut last = t;
        for n in 1..=1440 {
            let time = t + n as f32 / 60.;
            let now = a.clock(time);
            assert!(now >= last - 1e-6 && now - last < 0.031);
            last = now;
        }
        assert_eq!(last, t + 24.);
        // A second nearby stimulus can interrupt the walk before
        // the old route phase has been reached, without a position jump.
        let next = t + 8.;
        let here = crawler_path(0, a.clock(next)).0;
        alarm.step(here, next, 1.);
        let b = alarm.crawlers[0];
        assert!(b.onset > next);
        assert_eq!(b.clock(next), a.clock(next));
        assert!((b.clock(b.onset) - a.clock(b.onset)).abs() < 1e-5);
        assert!(b.curl(b.onset + 0.55) > 0.9);
    }

    #[test]
    fn weak_startle_stops_mid_stride_without_drawing_in_the_legs() {
        let a = Startle {
            power: 0.25,
            ..Startle::exhibit()
        };
        let stop = a.clock(a.onset + BRAKE);
        assert_eq!(a.clock(a.restart()), stop);
        assert!(a.restart() < a.onset + 2.1);
        assert_eq!(a.curl(a.onset + 0.6), 0.);
        assert_eq!(a.tuck(a.onset + 0.6, 0), 0.);
        assert!((a.clock(a.restart() + RAMP) - stop - RAMP * 0.5).abs() < 1e-5);
    }

    #[test]
    fn strong_startle_checks_the_water_before_putting_weight_on_the_feet() {
        let a = Startle::exhibit();
        let at = |age| a.onset + age;
        assert_eq!(a.curl(at(1.55)), 1.);
        assert_eq!(a.curl(at(0.15)), 0.);
        assert_eq!(a.check(at(1.55), 1), 0.);
        assert!(a.check(at(2.1), 1) > 0.3 && a.check(at(2.1), 0) < 0.03);
        assert_eq!(a.check(at(2.1), 1), a.check(at(2.3), 1));
        assert_eq!(a.tuck(at(2.1), 0), 1.);
        assert!(a.tuck(at(2.8), 0) < 0.3 && a.tuck(at(2.8), 31) > 0.95);
        for slot in 0..32 {
            assert_eq!(a.tuck(at(3.8), slot), 0.);
        }
        for j in 0..4 {
            assert_eq!(a.check(at(4.8), j), 0.);
        }
        assert_eq!(a.curl(at(3.8)), 0.);
        let stopped = a.clock(at(0.2));
        assert!((a.clock(at(3.9)) - stopped).abs() < 1e-5);
        let advance = a.clock(at(FIRST_STEP + 0.5)) - stopped;
        assert!((0.01..0.08).contains(&advance));
        assert!(a.clock(at(FIRST_STEP + RAMP)) - stopped > 0.8);
    }

    #[test]
    fn the_wave_must_reach_the_crawler_before_it_stops() {
        let t = 4.;
        let p = crawler_path(2, t).0;
        let mut alarms = Alarms::default();
        alarms.tap(p + V(0.2, 0., 0.), t);
        let response = alarms.crawlers[2];
        assert!(response.onset > t + 0.40 && response.onset < t + 0.7);
        assert_eq!(response.clock(t + 0.38), t + 0.38);
        let stop = response.clock(response.onset + BRAKE);
        assert_eq!(response.clock(t + 1.), stop);
        // A more distant wave still stops travel but only partially braces the body.
        assert!((0.1..0.4).contains(&response.curl(response.onset + 0.55)));
    }
}
