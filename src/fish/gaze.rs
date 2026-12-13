//! Eye movements run on the behaviour clock. The short saccade itself
//! is sampled within a tick, independently of the display frame rate.
use super::{Species, behaviour::Body};
use crate::{
    aquarium::DT,
    math::{Rng, V},
};

pub(super) enum Attention {
    Rest,
    Cruise,
    Explore,
    Food(V),
    Rival(V),
}

pub(super) struct Gaze {
    previous: [f32; 2],
    angles: [f32; 2],
    tracking: bool,
    hold: f32,
    wait: f32,
    rng: Rng,
}

impl Gaze {
    pub(super) fn new(phase: f32) -> Self {
        // Drawing more glances must never change the swimmer's decisions.
        let mut rng = Rng::new(0x7369_6768_7400_0000 ^ u64::from(phase.to_bits()));
        Self {
            previous: [0.; 2],
            angles: [0.; 2],
            tracking: false,
            hold: 0.,
            wait: rng.range(0.5, 4.5),
            rng,
        }
    }

    pub(super) fn step(&mut self, body: Body, scale: f32, attention: Attention) {
        self.previous = self.angles;
        self.hold = (self.hold - DT).max(0.);
        if let Attention::Food(p) | Attention::Rival(p) = attention {
            let offset = p - body.p;
            let direction = offset.unit();
            let ahead = body.forward().dot(direction);
            // Let the head do the large turn. Hysteresis prevents flicker
            // as an oblique target enters or leaves the forward field.
            let threshold = if self.tracking { 0.12 } else { 0.38 };
            if ahead > threshold {
                let (s, c) = body.yaw.sin_cos();
                let side = direction.dot(V(-s, 0., c));
                let close = (1. - offset.len() / (scale * 3.)).clamp(0., 1.);
                let strength = if matches!(attention, Attention::Rival(_)) {
                    0.14
                } else {
                    0.105 + 0.085 * close
                };
                let yaw = strength * (0.45 + 0.55 * ahead);
                // Both eyes turn towards the snout. The eye on the
                // target side needs slightly less rotation.
                for (angle, bias) in self.angles.iter_mut().zip([side, -side]) {
                    let target = yaw * (1. + 0.27 * bias);
                    *angle += (target - *angle) * if self.tracking { 0.55 } else { 1. };
                }
                self.tracking = true;
                self.hold = 2. * DT;
                return;
            }
        }
        if self.hold > 0. {
            return;
        }
        if self.angles != [0.; 2] {
            self.tracking = false;
            self.angles = [0.; 2];
            self.wait = self.rng.range(1.6, 5.8);
            return;
        }
        // Quiet fish scan less often. Explorers glance down their path
        // more frequently, without a fixed phase relative to the tail.
        self.wait -= DT
            * match attention {
                Attention::Rest => 0.46,
                Attention::Cruise => 1.,
                Attention::Explore => 1.65,
                Attention::Food(_) | Attention::Rival(_) => 0.,
            };
        if self.wait <= 0. {
            let yaw = self.rng.range(0.063, 0.11);
            self.angles = [yaw; 2];
            self.hold = self.rng.range(0.19, 0.48);
        }
    }

    pub(super) fn sample(&self, kind: Species, blend: f32) -> [f32; 4] {
        let duration = if self.angles == [0.; 2] { 0.12 } else { 0.078 };
        let u = (blend * DT / duration).min(1.);
        let ease = u * u * (3. - 2. * u);
        let [x, depth] = kind.eye_pivot();
        let angle = |i: usize| self.previous[i] + ease * (self.angles[i] - self.previous[i]);
        [angle(0), angle(1), x, depth]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swimmer() -> Body {
        Body {
            p: V::default(),
            yaw: 0.,
            pitch: 0.,
            yaw_rate: 0.,
            pitch_rate: 0.,
            speed: 0.3,
            beat: 0.,
        }
    }

    #[test]
    fn food_draws_both_eyes_forward_then_they_relax_after_the_bite() {
        let mut g = Gaze::new(1.);
        let b = swimmer();
        let kind = Species::Angel;
        g.step(b, 1., Attention::Food(V(-1., 0., 0.)));
        assert_eq!(g.angles, [0.; 2]);
        g.step(b, 1., Attention::Food(V(3., 0., 0.)));
        let far = g.angles[0];
        assert_eq!(g.sample(kind, 0.)[0], 0.);
        assert!(g.sample(kind, 0.25)[0] > 0. && g.sample(kind, 0.25)[0] < far);
        assert!(far > 0. && far == g.angles[1]);
        for _ in 0..12 {
            g.step(b, 1., Attention::Food(V(0.5, 0., 0.)));
        }
        assert!(g.angles[0] > far && g.angles[0] < 0.19);
        let close = g.angles;
        g.step(b, 1., Attention::Cruise);
        assert_eq!(g.angles, close);
        g.step(b, 1., Attention::Cruise);
        assert_eq!(g.sample(kind, 0.)[0], close[0]);
        assert!(g.sample(kind, 0.75)[0] > 0.);
        assert_eq!(g.sample(kind, 1.)[0], 0.);
    }

    #[test]
    fn turning_towards_a_rival_swaps_the_eye_bias() {
        let look = |side| {
            let mut g = Gaze::new(2.);
            g.step(swimmer(), 1., Attention::Rival(V(1., 0., side)));
            g.angles
        };
        let [a, b] = look(1.);
        assert!(a > b && b > 0.);
        assert_eq!(look(-1.), [b, a]);
    }

    #[test]
    fn spontaneous_glances_are_short_and_less_frequent_at_rest() {
        let mut resting = Gaze::new(0.5);
        let mut exploring = Gaze::new(0.5);
        let mut still = 0;
        let mut scanning = 0;
        let mut duration = 0;
        for _ in 0..800 {
            resting.step(swimmer(), 1., Attention::Rest);
            exploring.step(swimmer(), 1., Attention::Explore);
            still += usize::from(resting.angles[0] > 0.);
            if exploring.angles[0] > 0. {
                scanning += 1;
                duration += 1;
                assert!(duration <= 4 && exploring.angles[0] <= 0.11);
            } else {
                duration = 0;
            }
        }
        assert!(still > 0 && scanning > 2 * still && scanning < 200);
    }
}
