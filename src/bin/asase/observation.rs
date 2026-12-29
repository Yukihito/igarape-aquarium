//! Follow an animal discovered on foot, then return to the same spot.
use super::{
    Camera, State, V, abi, life,
    math::shortest,
    street,
    walk::{self, Walk},
};

pub(super) fn apparent(eye: V, mut p: V) -> V {
    // Match submergedClip in asase.metal, including grazing angles.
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

    fn pick(self, poses: &life::Poses, key: u32) -> Option<usize> {
        let candidates = if key == 1 {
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
    last: Option<View>,
    travel: Option<Travel>,
}

impl Observation {
    pub fn aspect(&self) -> f32 {
        self.last.map_or(1., |view| view.aspect)
    }

    fn begin(&mut self) {
        self.travel = self.last.map(|from| Travel { from, elapsed: 0. });
    }

    pub fn cancel(&mut self) {
        self.travel = None;
    }

    pub fn frame(&mut self, mut view: View, dt: f32) -> View {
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
        self.last = Some(view);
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

    pub(super) fn inspect(&mut self, key: u32) {
        let Some(view) = self.observation.last else {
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
        self.camera.preset(key);
        self.camera.follow = Some(id);
        self.camera.yaw = view.yaw();
        self.camera.pitch = view.pitch().clamp(0.70, 1.55);
        self.camera.track(&self.poses.animals);
        self.change_controls();
    }

    pub(super) fn toggle_walk(&mut self) {
        if let Some(back) = self.observation.back.take() {
            self.walk = Some(back.walk);
            self.camera = back.camera;
            self.observation.begin();
            self.change_controls();
        } else if self.walk.is_some() {
            self.observation = Observation::default();
            self.walk = None;
        } else {
            self.observation = Observation::default();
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
        s.event(13, 0., 0.);
        s.event(8, 147., 0.);
        s.event(11, 8., 0.);
        for _ in 0..360 {
            s.advance(1. / 60., 1.6);
        }
        s.event(11, 0., 0.);
        s.event(8, 0., 128.);
        s.advance(0.4, 1.6);
        s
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
        s.event(1, 0., 0.);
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
        s.event(13, 0., 0.);
        s.advance(1., 1.6);
        assert!(s.walk.is_some());
        assert_eq!(s.foot_waves().ring[0], 0.);
    }

    #[test]
    fn paused_observation_restores_crouch_lens_heading_and_position() {
        let mut s = approach();
        s.event(14, 0., 0.);
        s.event(9, -0.21, 0.);
        s.event(5, 0., 0.);
        for _ in 0..180 {
            s.advance(1. / 60., 1.6);
        }
        let before = s.advance(0., 1.6);
        s.event(2, 0., 0.);
        assert_eq!(s.camera.follow, Some(life::SWIMMERS + 3));
        let close = s.advance(0.8, 1.6);
        assert_eq!(close.eye_time[3], before.eye_time[3]);
        assert!(close.up_tan[3] < before.up_tan[3]);
        s.event(8, 100., -40.);
        s.event(9, -0.1, 0.);
        s.event(7, 0., 0.);
        s.advance(0.1, 1.6);
        s.event(13, 0., 0.);
        for _ in 0..48 {
            s.advance(1. / 60., 1.6);
        }
        assert_eq!(before, s.advance(0., 1.6));
        assert_eq!(s.focus_distance, 0.);
    }

    #[test]
    fn looking_away_does_not_reveal_a_remote_animal() {
        let mut s = State::default();
        s.event(25, 0., 0.);
        s.frozen = true;
        let sky = s.advance(0., 1.6);
        for key in [1, 2] {
            s.event(key, 0., 0.);
            assert!(s.walk.is_some());
            assert_eq!(s.advance(0.1, 1.6), sky);
        }
        s.event(13, 0., 0.);
        s.event(1, 0., 0.);
        assert_eq!(s.camera.follow, Some(0));
    }

    #[test]
    fn a_held_stick_cannot_cancel_a_discovery() {
        let mut s = approach();
        s.event(16, 0., 0.6);
        s.event(1, 0., 0.);
        s.event(15, 0., 0.);
        s.event(16, 0., 0.6);
        s.advance(0.2, 1.6);
        assert_eq!(s.camera.follow, Some(1));
        s.event(16, 0., 0.05);
        s.event(16, 0., 0.6);
        s.advance(0.1, 1.6);
        assert!(s.camera.follow.is_none());
        let midway = s.advance(0., 1.6);
        s.event(13, 0., 0.);
        assert_eq!(s.advance(0., 1.6), midway);
        s.advance(0.75, 1.6);
        assert!(s.walk.is_some() && s.observation.back.is_none());
    }
}
