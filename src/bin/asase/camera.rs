//! Update the camera on wall time, then pack an immutable view for Metal.
use super::{Camera, Frame, State, V, View, four, input::Motion, life, observation};

pub(super) fn sun() -> V {
    V(-0.74, 0.65, 0.06).unit()
}

impl State {
    pub(super) fn update_camera(&mut self, controls: Motion, dt: f32, scene_dt: f32, aspect: f32) {
        let Motion {
            turn,
            movement: input,
            ..
        } = controls;
        let view = if let Some(walk) = &self.walk {
            let view = walk.view();
            let stance = walk.stance();
            // Walking has no explicit subject. Meter depth around the sightline.
            // Keep a useful shadow footprint looking down, without sending
            // its centre to infinity when the walker looks at the skyline.
            // Keep the shadow texel size independent of head bob and uneven
            // terrain. Crouching to inspect the water still tightens the map.
            let d = (stance / (-view.forward.1).max(0.23)).clamp(0.62, 4.1);
            View {
                eye: view.eye,
                right: view.right,
                forward: view.forward,
                tan: view.tan,
                center: view.eye + view.forward * d,
                distance: d,
                focus: 0.,
                aspect,
            }
        } else {
            let cam = &mut self.camera;
            cam.yaw += turn.0 * 1.85;
            cam.pitch = (cam.pitch - turn.2 * 1.25).clamp(0.348, 1.55);
            // Focus stays on the animal even while it moves ahead of the
            // centre of the frame. Only automatic translation has inertia.
            let subject = cam.follow.map(|i| {
                let [x, y, z, _] = self.poses.animals[i].center;
                let p = V(x, y, z);
                let anchor = if i < life::SWIMMERS {
                    self.observation.swim(p, scene_dt, cam.distance, aspect)
                } else {
                    p
                };
                cam.center_on(anchor);
                (p, anchor)
            });
            let speed = dt * (cam.distance * 0.64).min(2.2);
            if input != V::default() {
                cam.move_by(speed * input.0, speed * input.2);
            }
            let (right, _, forward) = cam.axes();
            // Stop the orbit at the verge, even when inspecting the opposite kerb.
            let mut d = cam.distance;
            if forward.0.abs() > 0.0001 {
                d = d.min((4.26 + cam.target.0 * forward.0.signum()) / forward.0.abs());
            }
            let mut eye = cam.target - forward * d;
            // The closest zoom and a very shallow viewing angle can otherwise
            // put the lens underwater, especially when tracking a bottom dweller.
            eye.1 = eye.1.max(0.083);
            // Match the apparent depth in worldVertex, especially as the animal
            // descends while viewed at a grazing angle.
            let (focus, aim) = match subject {
                Some((p, anchor)) if cam.follow.is_some() => (
                    observation::apparent(eye, p),
                    observation::apparent(eye, anchor),
                ),
                _ => (cam.target, cam.target),
            };
            let forward = (aim - eye).unit();
            // Keep the focal plane on the apparent, refracted position, even
            // when a transparent fin lets us see the bottom at screen centre.
            View {
                eye,
                right,
                forward,
                tan: Camera::TAN_HALF_FOV,
                center: cam.target,
                distance: d,
                focus: (focus - eye).dot(forward),
                aspect,
            }
        };
        self.observation.candidate = Some(self.observation.transition(view, dt));
    }

    pub(super) fn frame(&self) -> Option<Frame> {
        let View {
            eye,
            right,
            forward,
            tan,
            center,
            distance: d,
            aspect,
            ..
        } = self.observation.candidate?;
        let up = right.cross(forward);
        let sun = sun();
        // Keep the bloom pass while any part of its angular footprint can
        // reach the frame. Test against the four normalized frustum planes.
        let bloom_cos = 0.962_f32;
        let margin = (1. - bloom_cos * bloom_cos).sqrt();
        let in_band = |axis: V, slope: f32| {
            sun.dot(axis).abs() <= sun.dot(forward) * slope + margin * (1. + slope * slope).sqrt()
        };
        let bloom = in_band(right, tan * aspect) && in_band(up, tan);
        Some(Frame {
            eye_time: four(eye, self.time as f32),
            right_aspect: four(right, aspect),
            up_tan: four(up, tan),
            forward: four(forward, d),
            // Asase uses light.w for peak film grain RMS in display values.
            light: four(sun, if self.grain_off { 0. } else { 1.65 / 255. }),
            // The shadow map uses just the XZ centre and extent. Reserve Y
            // for sky spill so the existing solar bloom stays independent.
            light_right: [
                center.0,
                f32::from(!self.spill_off),
                center.2,
                (d * 1.28).clamp(1.05, 7.0),
            ],
            light_up: self.ring,
            // The sky renderer fills focus.xy after this call.
            focus: [0., 0., if bloom { bloom_cos } else { 0. }, 0.],
        })
    }
}
