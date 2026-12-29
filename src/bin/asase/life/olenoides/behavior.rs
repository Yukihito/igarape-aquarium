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
}
const BRAKE: f32 = 0.15;
const RELEASE: f32 = 1.30;
const RECOVER: f32 = 4.6;

impl Startle {
    // Use the same expanding front as the surface and swimmer responses.
    // Check only at emission. Never restart a fold halfway through a stride.
    pub(in crate::life) fn listen(
        &mut self,
        id: usize,
        source: V,
        time: f32,
        strength: f32,
        range: f32,
        radius: fn(f32) -> f32,
    ) {
        if strength < 0.35 || (self.power > 0. && time >= self.onset && time < self.onset + RECOVER)
        {
            return;
        }
        for tick in 0..=48 {
            let delay = tick as f32 / 30.;
            let r = radius(delay);
            if r > range {
                break;
            }
            let p = crawler_path(id, time + delay).0;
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
                && (self.power == 0. || time >= self.onset || onset < self.onset)
                && (0..=16).all(|j| {
                    let q = source.lerp(p, j as f32 / 16.);
                    flooded(q.0, q.2)
                })
            {
                *self = Self {
                    onset,
                    power: ease((power - 0.35) / 0.48),
                };
            }
            break;
        }
    }

    pub(super) fn exhibit() -> Self {
        Self {
            onset: 9.,
            power: 1.,
        }
    }

    // Brake to a standstill, then make up the lost distance smoothly.
    // Retrace neither a planted foot nor the unwrapped stride phase.
    pub(super) fn clock(self, t: f32) -> f32 {
        let age = t - self.onset;
        if self.power == 0. || !(0.0..RECOVER).contains(&age) {
            return t;
        }
        let stopped = if age < BRAKE {
            let u = age / BRAKE;
            age * (1. - u * u * (1. - 0.5 * u))
        } else {
            let u = ((age - RELEASE) / (RECOVER - RELEASE)).max(0.);
            let span = RECOVER - 0.5 * BRAKE;
            0.5 * BRAKE + span * ease(u) - (RECOVER - RELEASE) * u * u * (1. - u)
        };
        t + (stopped - age) * self.power
    }

    pub(super) fn curl(self, t: f32) -> f32 {
        let age = t - self.onset;
        self.power * ease((age - 0.045) / 0.23) * ease((1.56 - age) / 0.52)
    }

    // The two antennae orient before the tail filaments. One feels
    // its way out of cover while the other is still drawn in.
    pub(super) fn fold(self, t: f32, j: usize) -> f32 {
        let age = t - self.onset;
        let lag = [0.014, 0., 0.085, 0.062][j];
        let release = [1.65, 1.44, 1.59, 1.72][j];
        self.power * ease((age - lag) / 0.27) * ease((release - age) / 0.59)
    }

    pub(super) fn tuck(self, t: f32, slot: usize) -> f32 {
        let pair = slot / 2;
        // Keep three pairs braced. Front legs withdraw first and
        // cautiously find support again before travel resumes.
        if matches!(pair, 4 | 7 | 10) {
            return 0.;
        }
        let offset = pair as f32 * 0.007 + 0.028 * (slot % 2) as f32;
        let age = t - self.onset;
        self.power * ease((age - offset) / 0.19) * ease((1.18 + offset - age) / 0.29)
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
        let probe = ease((0.77 - pace) / 0.65) * (0.60 + 0.40 * phase.sin()) * (1. - curl);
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
            *h += front * (self.raise * 2.9 * (1. - self.curl) - self.probe * 2.30 * free);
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
        for n in 1..=300 {
            let time = t + n as f32 / 60.;
            let now = a.clock(time);
            assert!(now >= last - 1e-6 && now - last < 0.031);
            last = now;
        }
        assert_eq!(last, t + 5.);
        alarm.step(at, t + 5., 1.);
        assert!(alarm.crawlers[0].onset > t + 5.);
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
        assert!(response.curl(t + 1.) > 0.4);
    }
}
