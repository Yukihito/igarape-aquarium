//! Follow an animal discovered on foot, then return to the same spot.
use super::{
    Action, Camera, State, V, abi, life,
    math::shortest,
    street,
    tracking::Spring,
    walk::{self, Walk},
};

pub(super) fn apparent(eye: V, mut p: V) -> V {
    // Match submergedClip in shore_projection.h, including grazing angles.
    if p.1 < 0. {
        let mu = (eye - p).unit().1.abs();
        p.1 *= mu / (0.7778 + mu * mu).sqrt();
    }
    p
}

#[derive(Clone, Copy)]
pub(super) struct View {
    pub eye: V,
    pub right: V,
    pub forward: V,
    pub tan: f32,
    pub center: V,
    pub distance: f32,
    pub focus: f32,
    pub aspect: f32,
}

impl View {
    // Mouse coordinates and replay inputs are in half screen heights.
    pub(super) fn water_point(self, x: f32, y: f32) -> Option<V> {
        let up = self.right.cross(self.forward);
        let ray = self.forward + (self.right * x + up * y) * self.tan;
        (ray.1 < -0.01).then(|| self.eye - ray * (self.eye.1 / ray.1))
    }

    fn yaw(self) -> f32 {
        self.right.2.atan2(self.right.0)
    }

    fn pitch(self) -> f32 {
        (-self.forward.1).clamp(-1., 1.).asin()
    }

    // Screen distance in half-heights, independent of window size.
    fn score(self, p: V) -> Option<f32> {
        let q = apparent(self.eye, p);
        let ray = q - self.eye;
        let depth = ray.dot(self.forward);
        if depth <= 0. {
            return None;
        }
        let scale = self.tan * depth;
        let x = ray.dot(self.right) / scale;
        let y = ray.dot(self.right.cross(self.forward)) / scale;
        let score = x.hypot(y);
        if x.abs() > self.aspect || score > 0.72 {
            return None;
        }

        // Test the refracted image against the actual paving. At a low
        // angle the near lip can hide a crawler on the far side of the drop.
        let length = ray.0.hypot(ray.2);
        let steps = (length / 0.018).ceil() as usize;
        for i in 1..steps {
            let r = self.eye + ray * (i as f32 / steps as f32);
            if r.1 <= 0.05 {
                let bed = apparent(self.eye, V(r.0, street::height(r.0, r.2), r.2));
                if bed.1 > r.1 {
                    return None;
                }
            }
        }
        Some(score)
    }

    fn pick(self, poses: &life::Poses, key: Action) -> Option<usize> {
        let candidates = if key == Action::Swimmer {
            0..life::SWIMMERS
        } else {
            life::SWIMMERS..life::COUNT
        };
        let mut best = None;
        let mut nearest = f32::INFINITY;
        for id in candidates {
            // A head or tail may be in the centre while the trunk is off
            // to one side. Also allow a partially hidden animal to be seen.
            for p in poses.sight_points(id) {
                if let Some(score) = self.score(p)
                    && score < nearest
                {
                    best = Some(id);
                    nearest = score;
                }
            }
        }
        best
    }
}

pub(super) struct ReturnPoint {
    walk: Walk,
    camera: Camera,
}

struct Travel {
    from: View,
    elapsed: f32,
}

#[derive(Default)]
pub(super) struct Observation {
    pub(super) back: Option<ReturnPoint>,
    // Rendering and lens queries use the latest tick. Picking and travel
    // use only a view accepted by the renderer, even after a dropped frame.
    pub(super) candidate: Option<View>,
    accepted: Option<View>,
    travel: Option<Travel>,
    swimmer: Option<Spring>,
}

impl Observation {
    pub fn displayed(&self) -> Option<View> {
        self.accepted
    }

    pub fn accept(&mut self) {
        if let Some(view) = self.candidate {
            self.accepted = Some(view);
        }
    }

    pub fn reset(&mut self) {
        self.cancel();
        self.back = None;
    }

    fn begin(&mut self) {
        self.swimmer = None;
        self.travel = self.accepted.map(|from| Travel { from, elapsed: 0. });
    }

    pub fn cancel(&mut self) {
        self.swimmer = None;
        self.travel = None;
    }

    pub fn swim(&mut self, p: V, dt: f32, distance: f32, aspect: f32) -> V {
        let spring = self.swimmer.get_or_insert_with(|| Spring::new(p));
        if dt > 0. {
            spring.advance(p, dt, distance, 4.6, (-dt / 0.8).exp());
        }
        // A swimmer including its appendages can already fill the short
        // side of the shot at macro distances. Leave the head some room.
        let span = distance * aspect.min(1.);
        let limit = (Camera::TAN_HALF_FOV * span - 0.19).clamp(0.045 * span, 0.135 * span);
        spring.look(p, limit)
    }

    pub fn transition(&mut self, mut view: View, dt: f32) -> View {
        if let Some(trip) = &mut self.travel {
            let from = trip.from;
            trip.elapsed += dt;
            let t = trip.elapsed / 0.64;
            // After orbiting to the other side or cycling to a distant
            // animal, cut back rather than flying across the whole street.
            if t >= 1.
                || (self.back.is_none()
                    && (from.right.dot(view.right) < 0.64
                        || from.forward.dot(view.forward) < 0.50
                        || (view.eye - from.eye).len() > 5.))
            {
                self.travel = None;
            } else if t == 0. {
                view = from;
            } else {
                let s = t * t * (3. - 2. * t);
                // Ease in log distance so the last centimetres of a
                // close-up don't rush by. Keep the horizon level.
                let ratio = view.distance / from.distance;
                let w = if (ratio - 1.).abs() < 0.01 {
                    s
                } else {
                    (ratio.powf(s) - 1.) / (ratio - 1.)
                };
                view.eye = from.eye.lerp(view.eye, w);
                view.center = from.center.lerp(view.center, w);
                // Walking normally meters around the sightline. Use its
                // estimated distance only until autofocus takes over.
                let focus = |v: View| if v.focus > 0. { v.focus } else { v.distance };
                view.focus = focus(from) + w * (focus(view) - focus(from));
                view.distance = from.distance + w * (view.distance - from.distance);
                view.tan = from.tan + s * (view.tan - from.tan);
                let yaw = from.yaw() + shortest(view.yaw() - from.yaw()) * s;
                let pitch = from.pitch() + (view.pitch() - from.pitch()) * s;
                view.right = V(yaw.cos(), 0., yaw.sin());
                view.forward = V::UP.cross(view.right) * pitch.cos() - V::UP * pitch.sin();
            }
        }
        view
    }
}

impl State {
    pub(super) fn foot_waves(&self) -> abi::Waves {
        let walker = self
            .walk
            .as_ref()
            .or_else(|| self.observation.back.as_ref().map(|b| &b.walk));
        walk::waves(walker, self.time as f32)
    }

    fn change_controls(&mut self) {
        // A held walking stick must not immediately pan off the animal.
        // The host clears input on mode changes, then polls the pad again.
        self.wait_for_neutral |= self.pad.movement != V::default();
        self.pad.movement = V::default();
        self.keys = 0;
    }

    pub(super) fn inspect(&mut self, key: Action) {
        let Some(view) = self.observation.displayed() else {
            return;
        };
        let Some(id) = view.pick(&self.poses, key) else {
            return;
        };
        let Some(mut walk) = self.walk.take() else {
            return;
        };
        walk.stop();
        self.observation.back = Some(ReturnPoint {
            walk,
            camera: self.camera,
        });
        self.observation.begin();
        self.camera.preset(key.preset());
        self.camera.follow = Some(id);
        self.camera.yaw = view.yaw();
        self.camera.pitch = view.pitch().clamp(0.70, 1.55);
        self.camera.acquire(&self.poses.animals);
        self.change_controls();
    }

    pub(super) fn toggle_walk(&mut self) {
        if let Some(back) = self.observation.back.take() {
            self.walk = Some(back.walk);
            self.camera = back.camera;
            self.observation.begin();
            self.change_controls();
        } else if self.walk.is_some() {
            self.observation.reset();
            self.walk = None;
        } else {
            self.observation.reset();
            self.walk = Some(Walk::default());
        }
        self.keys = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approach() -> State {
        let mut s = State::default();
        s.event(Action::Walk, 0., 0.);
        s.event(Action::Look, 147., 0.);
        s.event(Action::Keys, 8., 0.);
        for _ in 0..360 {
            s.advance(1. / 60., 1.6);
        }
        s.event(Action::Keys, 0., 0.);
        s.event(Action::Look, 0., 128.);
        s.advance(0.4, 1.6);
        s
    }

    #[test]
    fn swimmer_moves_first_and_the_camera_coasts_to_a_stop() {
        for (distance, aspect) in [(0.71, 1.6), (0.28, 1.6), (0.71, 0.65)] {
            let mut observation = Observation::default();
            let mut step = |x| observation.swim(V(x, 0., 0.), 1. / 60., distance, aspect).0;
            assert_eq!(step(0.), 0.);
            assert!(step(0.005) < 0.001);
            let mut prev = 0.;
            for i in 2..=180 {
                let x = i.min(60) as f32 * 0.005;
                let center = step(x);
                assert!(center >= prev - 1e-6 && center <= x + 1e-6);
                assert!(x - center < 0.136 * distance * aspect.min(1.));
                if i == 60 {
                    assert!(x - center > 0.04 * distance * aspect.min(1.));
                }
                prev = center;
            }
            assert!((prev - 0.3).abs() < 1e-4);
        }
    }

    #[test]
    fn pausing_keeps_the_offset_and_switching_animals_discards_it() {
        let mut s = State::default();
        s.event(Action::Swimmer, 0., 0.);
        for _ in 0..60 {
            s.advance(1. / 60., 1.6);
        }
        let [x, _, z, _] = s.poses.animals[0].center;
        assert!((s.camera.target.0 - x).hypot(s.camera.target.2 - z) > 0.01);
        s.event(Action::Pause, 0., 0.);
        let frame = s.advance(0., 1.6);
        assert_eq!(frame, s.advance(0.25, 1.6));
        s.event(Action::Next, 0., 0.);
        let cut = s.advance(0., 1.6);
        let [x, _, z, _] = s.poses.animals[1].center;
        assert_eq!([cut.light_right[0], cut.light_right[2]], [x, z]);
    }

    #[test]
    fn focus_on_the_refracted_image_but_never_through_paving() {
        let p = V(0.4, -0.25, 1.94);
        let looking_at = |eye: V| {
            let forward = (apparent(eye, p) - eye).unit();
            View {
                eye,
                forward,
                right: forward.cross(V::UP).unit(),
                tan: 0.574,
                center: p,
                distance: (p - eye).len(),
                focus: 0.,
                aspect: 1.6,
            }
        };
        let near = looking_at(V(0.4, 0.35, 2.6));
        assert!(near.score(p).unwrap() < 1e-5);
        assert!(
            (p - near.eye)
                .unit()
                .dot(near.right.cross(near.forward))
                .abs()
                > 0.05
        );
        // The same point lines up with the centre from the road too,
        // but there is dry asphalt between the camera and the pool.
        let far = looking_at(V(0.4, 0.06, -10.));
        assert!(far.score(p).is_none());
    }

    #[test]
    fn the_middle_pool_keeps_its_own_animals_and_waves() {
        let mut s = approach();
        let before = s.advance(0., 1.6);
        let waves = s.foot_waves();
        assert!(waves.ring[0] > 0.);
        s.event(Action::Swimmer, 0., 0.);
        assert_eq!(s.camera.follow, Some(1));
        assert_eq!(s.advance(0., 1.6), before);
        assert_eq!(s.foot_waves(), waves);
        let mut prev = before;
        for _ in 0..45 {
            let f = s.advance(1. / 60., 1.6);
            assert_eq!(f.right_aspect[1], 0.);
            assert!(f.eye_time[1] > 0.08);
            assert!((f.forward[3] - prev.forward[3]).abs() < 0.06);
            assert!(f.eye_time[3] > prev.eye_time[3]);
            prev = f;
        }
        assert_eq!(prev.forward[3], 0.71);
        s.advance(2., 1.6);
        assert_eq!(s.foot_waves().ring[0], 0.);
        s.event(Action::Walk, 0., 0.);
        s.advance(1., 1.6);
        assert!(s.walk.is_some());
        assert_eq!(s.foot_waves().ring[0], 0.);
    }

    #[test]
    fn paused_observation_restores_crouch_lens_heading_and_position() {
        let mut s = approach();
        s.event(Action::Crouch, 0., 0.);
        s.event(Action::Zoom, -0.21, 0.);
        s.event(Action::Pause, 0., 0.);
        for _ in 0..180 {
            s.advance(1. / 60., 1.6);
        }
        let before = s.advance(0., 1.6);
        s.event(Action::Crawler, 0., 0.);
        assert_eq!(s.camera.follow, Some(life::SWIMMERS + 3));
        let close = s.advance(0.8, 1.6);
        assert_eq!(close.eye_time[3], before.eye_time[3]);
        assert!(close.up_tan[3] < before.up_tan[3]);
        s.event(Action::Look, 100., -40.);
        s.event(Action::Zoom, -0.1, 0.);
        s.event(Action::Next, 0., 0.);
        s.advance(0.1, 1.6);
        s.event(Action::Walk, 0., 0.);
        for _ in 0..48 {
            s.advance(1. / 60., 1.6);
        }
        assert_eq!(before, s.advance(0., 1.6));
        assert_eq!(s.focus_distance(), 0.);
    }

    #[test]
    fn looking_away_does_not_reveal_a_remote_animal() {
        let mut s = State::default();
        s.event(Action::Sunrise, 0., 0.);
        s.frozen = true;
        let sky = s.advance(0., 1.6);
        for key in [Action::Swimmer, Action::Crawler] {
            s.event(key, 0., 0.);
            assert!(s.walk.is_some());
            assert_eq!(s.advance(0.1, 1.6), sky);
        }
        s.event(Action::Walk, 0., 0.);
        s.event(Action::Swimmer, 0., 0.);
        assert_eq!(s.camera.follow, Some(0));
    }

    #[test]
    fn a_held_stick_cannot_cancel_a_discovery() {
        let mut s = approach();
        s.event(Action::Stick, 0., 0.6);
        s.event(Action::Swimmer, 0., 0.);
        s.event(Action::ClearControls, 0., 0.);
        s.event(Action::Stick, 0., 0.6);
        s.advance(0.2, 1.6);
        assert_eq!(s.camera.follow, Some(1));
        s.event(Action::Stick, 0., 0.05);
        s.event(Action::Stick, 0., 0.6);
        s.advance(0.1, 1.6);
        assert!(s.camera.follow.is_none());
        let midway = s.advance(0., 1.6);
        s.event(Action::Walk, 0., 0.);
        assert_eq!(s.advance(0., 1.6), midway);
        s.advance(0.75, 1.6);
        assert!(s.walk.is_some() && s.observation.back.is_none());
    }
}
