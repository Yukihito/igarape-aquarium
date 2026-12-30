//! First-person exploration. The eye is attached to the walker, not a fish
//! or a point on the road. All distances are in metres.
use super::{V, abi, street};
use std::f32::consts::{PI, TAU};
use street::shoreline::{Source, Waterline};

// Each landing sends out a local ripple and a broader bow wave pushed
// ahead by the shoe. Keep both in world space when the walker turns.
#[derive(Clone, Copy, Default)]
pub(super) struct Footfall {
    pub point: V,
    push: V,
    pub time: f32,
    pub strength: f32,
}

pub struct Walk {
    position: V,
    yaw: f32,
    pitch: f32,
    velocity: V,
    stride: f32,
    crouching: bool,
    crouch: f32,
    lens: f32,
    steps: [Footfall; abi::SPLASHES],
    sway: f32,
}

pub struct View {
    pub eye: V,
    pub right: V,
    pub forward: V,
    pub tan: f32,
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
            steps: [Footfall::default(); abi::SPLASHES],
            sway: 0.,
        }
    }
}

impl Walk {
    pub fn sky_view() -> Self {
        Self {
            pitch: -0.46,
            ..Self::default()
        }
    }

    pub fn verge_view(index: u32) -> Self {
        let (x, z, yaw, pitch, lens) = match index {
            8 => (0.6, 0.2, 0., 0.11, 0.85),
            9 => (2.35, -1.65, 0.59, 0.38, 0.84),
            11 => (-0.4, -8.1, -1.94, -0.4, 0.77),
            12 => (1.58, 0., -1.44, -0.65, 0.73),
            14 => (2.2, 0., 1.84, -0.076, 0.52),
            15 => (0.58, 5., -0.32, 0.36, 0.52),
            16 => (2.8, -4.8, -1.48, 0.71, 0.52),
            // Face the washout as in the first frame of bank.scene.
            18 => (2.8, -4.8, 1.0888, 0.58156, 0.52),
            // Inspection views for the trunk charts and distant balconies.
            19 => (-3.96, -8.1, -1.94, 0.13, 0.63),
            20 => (2.3, -10.4, 0.30, -0.064, 0.18),
            _ => (-2.12, -2.3, -0.75, 0.03, 0.94),
        };
        Self {
            position: V(x, street::height(x, z), z),
            yaw,
            pitch,
            lens,
            ..Self::default()
        }
    }

    pub fn pole_view() -> Self {
        Self {
            position: V(-4.04, street::height(-4.04, 3.9), 3.9),
            yaw: -1.306,
            pitch: -0.442,
            lens: 0.52,
            ..Self::default()
        }
    }

    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + self.lens * yaw) % TAU;
        self.pitch = (self.pitch + self.lens * pitch).clamp(-1.35, 1.554);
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

    pub(super) fn stance(&self) -> f32 {
        1.24 - 0.79 * self.crouch
    }

    fn land<'a>(
        &mut self,
        foot: V,
        velocity: V,
        time: f32,
        water: &'a Waterline,
    ) -> Option<(Source<'a>, Footfall)> {
        let source = water.contact(foot)?;
        let depth = -street::height(foot.0, foot.2);
        if depth <= 0. {
            return None;
        }
        let wet = (depth / 0.055).min(1.).sqrt();
        self.steps.rotate_right(1);
        self.steps[0] = Footfall {
            point: foot,
            push: velocity * (0.26 + 0.13 * wet),
            time,
            strength: wet * (0.32 + 0.68 * (velocity.len() / 1.32).min(1.)),
        };
        Some((source, self.steps[0]))
    }

    pub fn advance<'a>(
        &mut self,
        dt: f32,
        input: V,
        time: f32,
        frozen: bool,
        water: &'a Waterline,
    ) -> Option<(Source<'a>, Footfall)> {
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
        let effort = input.len().min(1.);
        let intent = (right * input.0 + ahead * input.2).unit() * effort;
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
        // Preserve the length of the last step while decelerating.
        let reach = effort.max((self.velocity.len() / pace).min(1.));
        let stride = (0.635 - 0.28 * self.crouch) * (0.4 + 0.6 * reach);
        self.stride = (before + PI * distance / stride) % TAU;
        let landing = if !frozen && (self.stride < before || (before < PI && self.stride >= PI)) {
            // Interpolate the contact within the frame, including when
            // sliding along a kerb or letting go of the movement key.
            let over = (self.stride % PI) * stride / PI;
            let direction = (self.position - prev).unit();
            let foot = self.position
                + right * (if self.stride < PI { 0.093 } else { -0.093 })
                + direction * (stride * 0.54 - over);
            let speed = distance / dt;
            self.land(foot, direction * speed, time - over / speed, water)
        } else {
            None
        };
        if dt > 0. {
            self.sway = distance / dt;
        }
        landing
    }

    pub fn view(&self) -> View {
        let (s, c) = self.yaw.sin_cos();
        let right = V(c, 0., s);
        let ahead = V::UP.cross(right);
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
        }
    }
}

// Use the existing checked Metal layout. Both arrays contain radial
// wave parameters (world x/z, radius, peak slope), computed once per frame.
pub fn waves(walk: Option<&Walk>, time: f32) -> abi::Waves {
    let mut out = abi::Waves {
        splashes: [[0.; 4]; abi::SPLASHES],
        trains: [[0.; 4]; abi::WAVE_COUNT],
        ring: [0.; 4],
    };
    if let Some(walk) = walk {
        let mut center = V::default();
        let mut radius = 0.;
        for ((step, local), bow) in walk
            .steps
            .iter()
            .zip(&mut out.splashes)
            .zip(&mut out.trains)
        {
            let age = time - step.time;
            if step.strength == 0. || age >= 2.1 {
                break;
            }
            let p = step.point;
            let amp = step.strength * (age / 0.06).min(1.) * (1. - age / 2.1).powi(2);
            *local = [p.0, p.2, super::life::step_radius(age), 0.19 * amp];
            // The initial surge loses its forward momentum, leaving a
            // widening arc. At a crouch the displacement is much smaller.
            let push = step.push * (1. - (-4. * age).exp());
            let q = p + push;
            let offset = push.len();
            *bow = [q.0, q.2, 0.10 + 0.88 * age + offset, 0.22 * amp];

            // Enclose both wave fronts about the contact point. footWave
            // stops at 11 radians and contactWaves offsets each axis by at
            // most 15.5 mm. The mirror point of a valid echo is at least
            // as far from the contact as the water sample itself.
            let reach = (local[2] + 11. / 84.).max(bow[2] + offset + 11. / 57.) + 0.023;
            let origin = V(p.0, 0., p.2);
            let distance = (origin - center).len();
            if radius == 0. || distance + radius <= reach {
                center = origin;
                radius = reach;
            } else if distance + reach > radius {
                let expanded = (radius + distance + reach) * 0.5;
                center = center.lerp(origin, (expanded - radius) / distance);
                radius = expanded;
            }
            out.ring[0] += 1.;
        }
        out.ring = [out.ring[0], center.0, center.2, radius * radius];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_is_not_faster_and_looking_down_does_not_dive() {
        let water = Waterline::default();
        let travel = |fps: u32, input: V, pitch: f32| {
            let mut w = Walk {
                pitch,
                ..Walk::default()
            };
            let start = w.position;
            for _ in 0..fps {
                w.advance(1. / fps as f32, input, 0., false, &water);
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
        let water = Waterline::default();
        let mut w = Walk {
            pitch: 1.1,
            ..Walk::default()
        };
        let sight = |w: &Walk| w.stance() / w.pitch.tan();
        let before = sight(&w);
        w.crouch();
        for _ in 0..100 {
            w.advance(0.02, V::default(), 0., false, &water);
            let v = w.view();
            assert!((sight(&w) - before).abs() < 0.001);
            assert!(v.eye.1 > 0.3);
        }
        assert!(w.stance() < 0.46);
    }

    #[test]
    fn wet_footprints_overlap_then_fade_without_following_the_camera() {
        let water = Waterline::default();
        let mut w = Walk::default();
        let v = V(0., 0., -1.32);
        w.land(w.position, v, 0., &water);
        assert_eq!(waves(Some(&w), 0.1).ring[0], 0.);
        w.land(V(-3.2, 0., 0.6), v, 1., &water);
        let first = waves(Some(&w), 1.3);
        w.land(V(-3., 0., 0.), v, 1.5, &water);
        w.turn(1.82, 0.39);
        w.stop();
        let both = waves(Some(&w), 1.7);
        assert_eq!(both.ring[0], 2.);
        assert_eq!(first.splashes[0][..2], both.splashes[1][..2]);
        assert!(first.splashes[0][2] < both.splashes[1][2]);
        assert!(first.splashes[0][3] > both.splashes[1][3]);
        assert_eq!(waves(Some(&w), 3.2).ring[0], 1.);
        assert_eq!(waves(Some(&w), 3.7).ring, [0.; 4]);
    }

    #[test]
    fn step_bounds_include_displaced_crests_through_a_turn() {
        let mut w = Walk::default();
        assert_eq!(waves(None, 0.).ring, [0.; 4]);
        for (i, (point, push)) in [
            (V(0.2, 0., 2.), V(0.5, 0., 0.)),
            (V(-0.4, 0., 2.2), V(0., 0., -0.4)),
            (V(-0.3, 0., 2.9), V(-0.2, 0., -0.5)),
        ]
        .into_iter()
        .enumerate()
        {
            w.steps[i] = Footfall {
                point,
                push,
                time: 1. - 0.45 * i as f32,
                strength: 1.,
            };
        }
        for frame in 0..=130 {
            let waves = waves(Some(&w), 1. + frame as f32 / 60.);
            let [count, x, z, radius_sq] = waves.ring;
            if frame == 0 {
                assert_eq!(count, 3.);
            }
            for i in 0..count as usize {
                for (wave, k) in [(waves.splashes[i], 84.), (waves.trains[i], 57.)] {
                    let distance = (wave[0] - x).hypot(wave[1] - z);
                    let jitter = 0.0155 * 2_f32.sqrt();
                    assert!(distance + wave[2] + 11. / k + jitter < radius_sq.sqrt());
                }
            }
        }
    }

    #[test]
    fn bow_wave_reaches_the_default_view_while_walking() {
        let water = Waterline::default();
        let mut w = Walk::default();
        let mut visible = false;
        for i in 1..=600 {
            let t = i as f32 / 60.;
            w.advance(1. / 60., V(0., 0., 1.), t, false, &water);
            let view = w.view();
            let bottom = view.forward - view.right.cross(view.forward) * view.tan;
            let point = view.eye - bottom * (view.eye.1 / bottom.1);
            let ahead = V::UP.cross(view.right);
            for [x, z, radius, peak] in waves(Some(&w), t).trains {
                let crest = V(x, 0., z) + ahead * radius;
                if peak > 0.06
                    && (crest - point).dot(ahead) > 0.15
                    && street::height(crest.0, crest.2) < -0.01
                {
                    visible = true;
                }
            }
        }
        assert!(visible);
    }

    #[test]
    fn footsteps_reach_water_and_stop_at_the_path_boundary() {
        let water = Waterline::default();
        let mut w = Walk::default();
        let mut wet = false;
        for i in 0..700 {
            w.advance(0.05, V(0., 0., 1.), i as f32 * 0.05, false, &water);
            let view = w.view();
            wet |= w.steps[0].strength > 0.;
            assert!(view.eye.1 > 1. && view.eye.0.abs() < 4.4 && view.eye.2.abs() < 11.);
        }
        assert!(wet);
        assert_eq!(w.position.2, -10.5);
    }
}
