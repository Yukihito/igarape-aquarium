//! Translational camera follow shared by the aquarium and the shallows.
use crate::math::V;

#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub target: V,
    pub anchor: V,
    pub velocity: V,
    rate: f32,
}

impl Spring {
    pub fn new(target: V) -> Self {
        Self {
            target,
            anchor: target,
            ..Self::default()
        }
    }

    pub fn advance(&mut self, target: V, dt: f32, distance: f32, response: f32, retain: f32) {
        // Aim at the midpoint so the end pose doesn't get a full tick's
        // head start. Tighten gradually before a dash reaches the limit.
        let aim = self.target.lerp(target, 0.5);
        self.target = target;
        let error = self.anchor - aim;
        let offset2 = error.dot(error) / distance.powi(2);
        // At high magnification, losing the extra damping immediately
        // can carry the lens past an animal that stopped abruptly.
        let floor = response + (self.rate - response) * retain;
        let rate = (response + 430. * offset2).clamp(floor, 19.);
        self.rate = rate;
        // Analytic step for a critically damped spring in world space.
        let step = (self.velocity + error * rate) * dt;
        let decay = (-rate * dt).exp();
        self.anchor = aim + (error + step) * decay;
        self.velocity = (self.velocity - step * rate) * decay;
    }

    pub fn look(&self, target: V, limit: f32) -> V {
        // Softly limit the visible lag without clamping the spring itself.
        // The eighth power leaves small movements almost entirely free.
        let lag = self.anchor - target;
        let ratio2 = lag.dot(lag) / (limit * limit);
        target + lag / (1. + ratio2.powi(4)).powf(0.125)
    }
}
