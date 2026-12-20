//! First-person exploration. The eye is attached to the walker, not a fish
//! or a point on the road. All distances are in metres.
use super::{V, street};
use std::f32::consts::{PI, TAU};

pub struct Walk {
    position: V,
    yaw: f32,
    pitch: f32,
    velocity: V,
    stride: f32,
    crouching: bool,
    crouch: f32,
    lens: f32,
    ripple: [f32; 4],
    sway: f32,
}

pub struct View {
    pub eye: V,
    pub right: V,
    pub forward: V,
    pub tan: f32,
    pub ripple: [f32; 4],
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            position: V(-2.28, 0.035, 10.4),
            yaw: -0.064,
            pitch: 0.477,
            velocity: V::default(),
            stride: 0.,
            crouching: false,
            crouch: 0.,
            lens: 1.,
            ripple: [0.; 4],
            sway: 0.,
        }
    }
}

impl Walk {
    pub fn look(&mut self, dx: f32, dy: f32) {
        let gain = 0.0026 * self.lens;
        self.yaw = (self.yaw + gain * dx) % TAU;
        self.pitch = (self.pitch + gain * dy).clamp(-1.35, 1.554);
    }

    pub fn zoom(&mut self, amount: f32) {
        self.lens = (self.lens * amount.exp()).clamp(0.52, 1.);
    }

    pub fn crouch(&mut self) {
        self.crouching = !self.crouching;
    }

    pub fn stop(&mut self) {
        self.velocity = V::default();
        self.sway = 0.;
    }

    fn stance(&self) -> f32 {
        1.24 - 0.79 * self.crouch
    }

    pub fn advance(&mut self, dt: f32, input: V, time: f32, frozen: bool) -> View {
        let (s, c) = self.yaw.sin_cos();
        let right = V(c, 0., s);
        let ahead = V::UP.cross(right);
        let old_height = self.stance();
        self.crouch += (f32::from(self.crouching) - self.crouch) * (1. - (-8. * dt).exp());
        // Keep the same spot in sight when lowering the eyes to examine it.
        if self.pitch > 0. && old_height != self.stance() {
            self.pitch = (self.pitch.tan() * self.stance() / old_height)
                .atan()
                .min(1.554);
        }
        let pace = 1.32 - 0.90 * self.crouch;
        let intent = (right * input.0 + ahead * input.2).unit();
        let response = if input == V::default() { 19. } else { 10. };
        // Integrate the acceleration curve over the frame. Fast and slow
        // machines should stop at the same spot after a short key press.
        let desired = intent * pace;
        let gain = 1. - (-response * dt).exp();
        let prev = self.position;
        let next = prev + desired * dt + (self.velocity - desired) * (gain / response);
        self.velocity = self.velocity.lerp(desired, gain);
        self.position.0 = next.0.clamp(-4.04, 4.04);
        self.position.2 = next.2.clamp(-10.5, 10.5);
        let distance = (self.position - prev).len();
        let ground = street::height(self.position.0, self.position.2);
        // Smooth out the broken lip and the individual stones underfoot.
        self.position.1 += (ground.max(-0.15) - prev.1) * (1. - (-6. * dt).exp());
        let before = self.stride;
        self.stride = (before + PI * distance / (0.635 - 0.28 * self.crouch)) % TAU;
        if !frozen && (self.stride < before || (before < PI && self.stride >= PI)) {
            let foot = self.position
                + right * (if self.stride < PI { 0.093 } else { -0.093 })
                + intent * 0.15;
            if street::height(foot.0, foot.2) < -0.003 {
                self.ripple = [foot.0, foot.2, time, 0.52];
            }
        }
        if dt > 0. {
            self.sway = distance / dt;
        }
        let weight = self.sway;
        let eye = self.position
            + V::UP * (self.stance() + 0.009 * weight * (2. * self.stride).sin())
            + right * (0.012 * weight * self.stride.sin());
        let (h, v) = self.pitch.sin_cos();
        View {
            eye,
            right,
            forward: ahead * v - V::UP * h,
            tan: 0.574 * self.lens,
            ripple: self.ripple,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_is_not_faster_and_looking_down_does_not_dive() {
        let travel = |fps: u32, input: V, pitch: f32| {
            let mut w = Walk {
                pitch,
                ..Walk::default()
            };
            let start = w.position;
            for _ in 0..fps {
                w.advance(1. / fps as f32, input, 0., false);
            }
            let delta = w.position - start;
            V(delta.0, 0., delta.2).len()
        };
        let d = travel(60, V(0., 0., 1.), 0.);
        assert!((1.1..1.3).contains(&d));
        assert!((travel(30, V(1., 0., 1.), 1.54) - d).abs() < 0.001);
        assert!((travel(120, V(0., 0., 1.), -0.8) - d).abs() < 0.001);
    }

    #[test]
    fn crouching_keeps_the_ground_point_in_view() {
        let mut w = Walk {
            pitch: 1.1,
            ..Walk::default()
        };
        let sight = |w: &Walk| w.stance() / w.pitch.tan();
        let before = sight(&w);
        w.crouch();
        for _ in 0..100 {
            let v = w.advance(0.02, V::default(), 0., false);
            assert!((sight(&w) - before).abs() < 0.001);
            assert!(v.eye.1 > 0.3);
        }
        assert!(w.stance() < 0.46);
    }

    #[test]
    fn footsteps_reach_water_and_stop_at_the_path_boundary() {
        let mut w = Walk::default();
        let mut wet = false;
        for i in 0..700 {
            let view = w.advance(0.05, V(0., 0., 1.), i as f32 * 0.05, false);
            wet |= view.ripple[3] > 0.;
            assert!(view.eye.1 > 1. && view.eye.0.abs() < 4.4 && view.eye.2.abs() < 11.);
        }
        assert!(wet);
        assert_eq!(w.position.2, -10.5);
    }
}
