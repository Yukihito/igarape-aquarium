//! Discrete commands are applied once. Held controls are sampled per camera tick.
use super::{Action, State, V, capture, life, walk};

// Both sticks use a circular dead zone, so very small corrections are
// possible in any direction without drift pulling us off a tracked animal.
fn stick(x: f32, y: f32, dead: f32) -> V {
    let raw = V(x, 0., y);
    let r = raw.len();
    if r <= dead {
        return V::default();
    }
    raw * (((r.min(1.) - dead) / (1. - dead)) / r)
}

#[derive(Default)]
pub(super) struct Pad {
    pub movement: V,
    look: V,
    zoom: f32,
}

impl Action {
    // Snapshot view numbers are a separate, persistent command-line format.
    pub(super) fn preset(self) -> u32 {
        match self {
            Self::Reset => 0,
            Self::Swimmer => 1,
            Self::Crawler => 2,
            Self::Overview => 3,
            Self::Street => 4,
            Self::Pole => 7,
            Self::Bend => 8,
            Self::Verge => 9,
            Self::Cutting => 10,
            Self::Sunbeams => 11,
            Self::Sunrise => 12,
            _ => unreachable!("not a camera preset"),
        }
    }
}

pub(super) struct Motion {
    pub movement: V,
    pub turn: V,
    pub zoom: f32,
}

impl State {
    pub(super) fn command(name: &str) -> Option<(Action, usize)> {
        Action::command(name)
    }

    pub(super) fn apply_inputs(&mut self, inputs: &[capture::Input], aspect: f32) {
        // A tape can start with a tap. Establish its opening shot before
        // processing the first batch, just like an already visible window.
        if self.observation.candidate.is_none() {
            self.tick(0., aspect);
            self.observation.accept();
        }
        for &capture::Input(action, [x, y, _]) in inputs {
            self.event(action, x, y);
        }
    }

    pub(super) fn controls(&self, dt: f32) -> Motion {
        let key = |n: u32| ((self.keys >> n) & 1) as f32;
        let keys = V(key(1) - key(0), 0., key(3) - key(2));
        let input = if self.keys != 0 {
            keys
        } else {
            self.pad.movement
        };
        // Sticks give rates, unlike mouse deltas. Soften the centre for
        // inspecting tiny animals, with a quicker turn near the rim.
        let look = self.pad.look;
        let turn = look * (dt * (0.28 + 0.72 * look.len()));
        Motion {
            movement: input,
            turn,
            zoom: dt * self.pad.zoom * 1.15,
        }
    }

    pub(super) fn zoom(&mut self, amount: f32) {
        if let Some(walk) = &mut self.walk {
            walk.zoom(amount);
        } else {
            self.camera.distance = (self.camera.distance * amount.exp()).clamp(0.28, 8.);
        }
    }

    pub(super) fn event(&mut self, action: Action, x: f32, y: f32) {
        use Action::*;
        let cam = &mut self.camera;
        match action {
            Walk => self.toggle_walk(),
            Crouch => {
                if let Some(walk) = &mut self.walk {
                    walk.crouch();
                }
            }
            ClearControls => {
                self.keys = 0;
                self.pad = Pad::default();
                if let Some(walk) = &mut self.walk {
                    walk.stop();
                }
            }
            Stick => {
                let movement = stick(x, y, 0.15);
                if movement == V::default() {
                    self.wait_for_neutral = false;
                }
                if !self.wait_for_neutral {
                    self.pad.movement = movement;
                }
            }
            Aim => self.pad.look = stick(x, y, 0.14),
            // The device driver adapter has already removed the radial
            // dead zone. Preserve the slow turn just beyond its edge.
            CalibratedAim => self.pad.look = stick(x, y, 0.),
            Triggers => self.pad.zoom = stick(x - y, 0., 0.06).0,
            Pole => {
                self.observation.reset();
                self.walk = Some(walk::Walk::pole_view());
                self.keys = 0;
            }
            Bend | Verge | Cutting | Sunbeams | Sunrise => {
                self.observation.reset();
                self.walk = Some(walk::Walk::verge_view(action.preset()));
                self.keys = 0;
            }
            Reset if self.walk.is_some() => {
                self.observation.reset();
                self.walk = Some(walk::Walk::default());
                self.keys = 0;
            }
            Swimmer | Crawler if self.walk.is_some() => self.inspect(action),
            Reset | Swimmer | Crawler | Overview | Street => {
                self.observation.cancel();
                if !matches!(action, Swimmer | Crawler) {
                    self.observation.back = None;
                }
                self.walk = None;
                self.keys = 0;
                cam.preset(action.preset());
                cam.acquire(&self.poses);
            }
            Pause => self.frozen = !self.frozen,
            Bounce => self.details.bounce_off ^= true,
            Probes => self.details.probes_off ^= true,
            Micro => self.details.micro_off ^= true,
            Grain => self.grain_off = !self.grain_off,
            Spill => self.spill_off = !self.spill_off,
            Adaptation => self.adaptation_off = !self.adaptation_off,
            FocusDrift => self.focus_drift_off = !self.focus_drift_off,
            DepthOfField => self.dof_off = !self.dof_off,
            Previous | Next if self.walk.is_none() => {
                self.observation.cancel();
                if let Some(i) = cam.follow {
                    let (lo, n) = if i < life::SWIMMERS {
                        (0, life::SWIMMERS)
                    } else {
                        (life::SWIMMERS, life::COUNT - life::SWIMMERS)
                    };
                    cam.follow =
                        Some(lo + (i - lo + if action == Previous { n - 1 } else { 1 }) % n);
                    cam.acquire(&self.poses);
                }
            }
            Look => {
                if let Some(walk) = &mut self.walk {
                    walk.turn(x * 0.0026, y * 0.0026);
                } else {
                    cam.yaw += x * 0.005;
                    cam.pitch = (cam.pitch + y * 0.004).clamp(0.348, 1.55);
                }
            }
            Zoom => self.zoom(x),
            Pan if self.walk.is_none() => cam.move_by(-x * cam.distance, y * cam.distance),
            Keys => self.keys = x as u32,
            Tap => {
                if let Some(view) = self.observation.displayed()
                    && let Some(hit) = view.water_point(x, y)
                    && let Some(source) = self.water.tap(view.eye, hit)
                {
                    let p = source.point();
                    let t = self.time as f32;
                    self.ring = [p.0, p.2, t, 1.];
                    self.alarms.tap(source, t);
                }
            }
            Previous | Next | Pan => {} // Only available in orbit.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Frame, shore_event};

    fn replay(script: &str, last: usize, mut check: impl FnMut(usize, &State, &Frame)) {
        let tape = capture::Tape::parse(script).unwrap();
        let mut s = State {
            time: tape.time.unwrap(),
            ..Default::default()
        };
        s.start_view(tape.view);
        let aspect = 16. / 9.;
        for i in 0..=last {
            let previous = s.frame();
            tape.apply(i, &mut s, aspect);
            s.advance(if i == 0 { 0. } else { 1. / 60. }, aspect);
            if let Some(previous) = previous {
                check(i, &s, &previous);
            }
        }
    }

    // Inverse check: project the emitted ring into the last *drawn* frame,
    // not the next camera destination or the simulation's current target.
    fn check_tap(s: &State, previous: &Frame, x: f32, y: f32) {
        let vec = |p: [f32; 4]| V(p[0], p[1], p[2]);
        let [a, b, t, on] = s.ring;
        assert_eq!((t, on), (previous.eye_time[3], 1.));
        let delta = V(a, 0., b) - vec(previous.eye_time);
        let scale = previous.up_tan[3] * delta.dot(vec(previous.forward));
        assert!(scale > 0.);
        let u = delta.dot(vec(previous.right_aspect)) / scale;
        let v = delta.dot(vec(previous.up_tan)) / scale;
        assert!((u - x).hypot(v - y) < 0.00001, "({u}, {v}) vs ({x}, {y})");
    }

    #[test]
    fn dropped_camera_updates_do_not_redirect_a_tap() {
        let mut s = State::default();
        s.start_view(1);
        let first = s.advance(0., 1.6);
        // Encode two different views without handing either to the GPU.
        for _ in 0..2 {
            s.event(Action::Look, 50., 10.);
            s.tick(0., 1.6);
            assert_ne!(s.frame().unwrap().forward, first.forward);
            s.event(Action::Tap, 0.1, 0.);
            check_tap(&s, &first, 0.1, 0.);
        }
        let latest = s.frame().unwrap();
        unsafe { crate::shore_accept_view(&mut s) };
        s.event(Action::Tap, 0.1, 0.);
        check_tap(&s, &latest, 0.1, 0.);
    }

    #[test]
    fn reads_and_zero_displacements_never_move_or_release_a_subject() {
        let mut s = State {
            time: 17.65,
            ..Default::default()
        };
        s.start_view(1);
        assert!(s.draw().is_none());
        s.advance(0., 1.6);
        s.event(Action::Tap, 0., 0.);
        s.event(Action::Keys, 8., 0.);
        s.event(Action::Pan, 0., 0.);
        let tracks = s.alarms.imprints().to_vec();
        let ring = s.ring;
        assert_eq!(ring[3], 1.);
        let first = s.draw().unwrap();
        let view = s.observation.displayed().unwrap();
        for _ in 0..12 {
            let next = s.draw().unwrap();
            assert_eq!(s.frame().unwrap(), first.model.frame);
            assert_eq!(next.model.frame, first.model.frame);
            assert!(next.model.poses == first.model.poses);
            assert_eq!(next.model.feet.tips, first.model.feet.tips);
            assert_eq!(next.model.plates.frames, first.model.plates.frames);
            assert_eq!(next.wakes, first.wakes);
            assert_eq!(next.plumes, first.plumes);
            assert_eq!(next.waves, first.waves);
            assert_eq!(
                s.observation.displayed().unwrap().water_point(0.1, 0.),
                view.water_point(0.1, 0.)
            );
        }
        s.advance(0., 1.6);
        assert_eq!(s.camera.follow, Some(0));
        assert_eq!(s.time, 17.65);
        assert_eq!(s.ring, ring);
        assert_eq!(s.alarms.imprints(), tracks);
        s.advance(0.1, 1.6);
        assert!(s.camera.follow.is_none());
    }

    #[test]
    fn abandoned_frame_does_not_replace_the_click_camera() {
        let mut s = State {
            time: 17.65,
            ..Default::default()
        };
        s.start_view(1);
        let shown = s.advance(0., 1.6);
        s.event(Action::Look, 130., 45.);
        s.tick(0.03, 1.6);
        assert_ne!(s.frame().unwrap().forward, shown.forward);
        s.event(Action::Tap, 0.13, 0.);
        let mut expected = shown;
        // A failed render still consumed simulation time.
        expected.eye_time[3] = s.time as f32;
        check_tap(&s, &expected, 0.13, 0.);
    }

    #[test]
    fn taps_stay_on_screen_during_both_legs_of_a_paused_transition() {
        replay(
            include_str!("../../../scenes/shore-input/travel.scene"),
            484,
            |i, s, f| {
                match i {
                    385..=425 => assert_eq!(s.camera.follow, Some(1)),
                    426.. => assert!(s.walk.is_some()),
                    _ => {}
                }
                if (396..447).contains(&i) {
                    assert_eq!(s.time as f32, f.eye_time[3]);
                }
                if i == 402 {
                    check_tap(s, f, 0.12, -0.14);
                }
                if i == 439 {
                    check_tap(s, f, -0.09, -0.08);
                }
            },
        );
    }

    #[test]
    fn a_tap_between_press_and_release_does_not_pan_or_cancel_tracking() {
        replay(
            include_str!("../../../scenes/shore-input/held.scene"),
            59,
            |i, s, f| {
                assert_eq!(s.camera.follow, Some(0));
                match i {
                    4 => check_tap(s, f, 0., 0.),
                    7 => check_tap(s, f, 0.08, -0.04),
                    10 => check_tap(s, f, -0.14, 0.03),
                    _ => {}
                }
            },
        );
    }

    #[test]
    fn pad_rates_use_camera_time_and_focus_loss_clears_them() {
        replay(
            include_str!("../../../scenes/shore-input/pad.scene"),
            43,
            |i, s, f| {
                let frame = s.frame().unwrap();
                if (4..19).contains(&i) {
                    assert_eq!(frame.eye_time[3], f.eye_time[3]);
                }
                if i == 8 {
                    assert_ne!(frame.forward, f.forward);
                    assert!(frame.forward[3] < f.forward[3]);
                }
                if i == 13 {
                    check_tap(s, f, 0., 0.);
                }
                if (14..19).contains(&i) {
                    assert_eq!(&frame, f);
                }
                assert_eq!(s.camera.follow.is_some(), i < 32);
            },
        );
    }

    #[test]
    fn replay_can_tap_the_opening_view_before_the_first_tick() {
        let tape = capture::Tape::parse("asase 1 17.3 0 1\n0 tap 0 0\n0 mark").unwrap();
        let mut s = State {
            time: tape.time.unwrap(),
            ..Default::default()
        };
        s.start_view(tape.view);
        tape.apply(0, &mut s, 1.6);
        assert_eq!(s.time, 17.3);
        assert_eq!(s.camera.follow, Some(0));
        check_tap(&s, &s.frame().unwrap(), 0., 0.);
    }

    #[test]
    fn wire_commands_round_trip_and_bad_inputs_are_ignored() {
        for &action in Action::ALL {
            assert_eq!(Action::decode(action as u32), Some(action));
        }
        let mut s = State::default();
        let initial = s.advance(0., 1.6);
        for (id, x) in [(19, 1.), (u32::MAX, 1.), (Action::Zoom as u32, f32::NAN)] {
            assert!(!unsafe { shore_event(&mut s, id, x, 0.) });
            assert_eq!(s.advance(0., 1.6), initial);
        }
        for bad in ["aim 1.1 0", "triggers 0 -0.1", "triggers 2 0"] {
            assert!(capture::Tape::parse(&format!("asase 0 0 0 1\n0 {bad}\n0 mark")).is_err());
        }
    }
}
