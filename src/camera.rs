//! Close-up tracking. Keep the user's orbit and zoom separate from the
//! short-lived correction for a branch or leaf between the lens and the face.
use crate::{
    math::{V, shortest},
    mesh::Mesh,
};

// Static silhouettes at rest. Sampling a few rays through this coarse map
// avoids following each swaying leaf tip or storing a second triangle mesh.
// One vertical bit column covers the tank from below the bed to the surface.
const CELL: f32 = 0.05;
const WIDTH: usize = 440;
const DEPTH: usize = 300;
pub struct Scenery(Vec<u128>);

fn cell(p: V) -> Option<(usize, u128)> {
    let x = ((p.0 + 11.) / CELL).floor() as i32;
    let y = ((p.1 + 1.) / CELL).floor() as i32;
    let z = ((p.2 + 9.) / CELL).floor() as i32;
    if (0..WIDTH as i32).contains(&x) && (0..DEPTH as i32).contains(&z) && (0..128).contains(&y) {
        Some((z as usize * WIDTH + x as usize, 1 << y))
    } else {
        None
    }
}

impl Scenery {
    pub fn new(mesh: &Mesh) -> Self {
        let mut columns = vec![0; WIDTH * DEPTH];
        for tri in mesh.indices.chunks_exact(3) {
            let a = &mesh.vertices[tri[0] as usize];
            if a.animal >= 0. || !matches!(a.material as u8, 1..=4 | 11 | 12) {
                continue;
            }
            let [a, b, c] = [
                a.p,
                mesh.vertices[tri[1] as usize].p,
                mesh.vertices[tri[2] as usize].p,
            ];
            // Fill the triangle, not its bounding box: leave the gaps between
            // stems open. The number of samples follows the local span.
            let steps = |d: f32| (d / (CELL * 0.6)).ceil().max(1.) as usize;
            let rows = steps((b - a).len().max((c - a).len()));
            for i in 0..=rows {
                let t = i as f32 / rows as f32;
                let left = a.lerp(b, t);
                let right = a.lerp(c, t);
                let n = steps((right - left).len());
                for j in 0..=n {
                    if let Some((index, bit)) = cell(left.lerp(right, j as f32 / n as f32)) {
                        columns[index] |= bit;
                    }
                }
            }
        }
        Self(columns)
    }

    fn blocked(&self, from: V, eye: V) -> bool {
        let d = eye - from;
        let length = d.len();
        let ray = d.unit();
        let mut t = CELL;
        while t < length - 0.07 {
            if let Some((index, bit)) = cell(from + ray * t)
                && self.0[index] & bit != 0
            {
                return true;
            }
            t += CELL * 0.5;
        }
        false
    }

    fn obstruction(&self, subject: &Subject, look: V, yaw: f32, elevation: f32) -> usize {
        let (s, c) = yaw.sin_cos();
        let (e, k) = elevation.sin_cos();
        let camera = look + V(s * k, e, c * k) * subject.distance;
        [subject.mouth, subject.eye, subject.look]
            .into_iter()
            .filter(|&p| self.blocked(p, camera))
            .count()
    }

    // Leave steep overhead views to an explicit drag.
    fn opening(
        &self,
        subject: &Subject,
        look: V,
        yaw: f32,
        elevation: f32,
        min_lift: f32,
    ) -> Option<f32> {
        [0., 0.15, 0.29, 0.45, 0.64].into_iter().find(|&lift| {
            lift >= min_lift
                && (lift == 0. || elevation + lift <= 1.)
                && self.obstruction(subject, look, yaw, elevation + lift) == 0
        })
    }
}

pub struct Subject {
    pub look: V,
    pub pecking: bool,
    pub mouth: V,
    pub eye: V,
    pub heading: f32,
    pub follow_heading: bool,
    pub distance: f32,
    pub focus_margin: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Follow {
    pub time: f64,
    target: V,
    anchor: V,
    velocity: V,
    hold: f32,
    heading: f32,
    orbit_offset: f32,
    obstructed: f32,
    clear: f32,
    goal: f32,
    lift: f32,
}

impl Follow {
    pub fn new(time: f64, subject: &Subject) -> Self {
        Self {
            time,
            heading: subject.heading,
            target: subject.look,
            anchor: subject.look,
            ..Self::default()
        }
    }

    // A cut to another animal has no previous shot to ease out of.
    // Find a clear angle now, even if the simulation clock is paused.
    pub fn acquire(&mut self, subject: &Subject, yaw: f32, elevation: f32, scenery: &Scenery) {
        let yaw = yaw + self.heading;
        if scenery.obstruction(subject, subject.look, yaw, elevation) < 2 {
            return;
        }
        // A leaf directly over the animal can block every vertical
        // opening. Try both sides without changing the user's orbit for
        // the next selection. Keep this offset stable throughout the shot.
        for step in [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6, 7, -7, 8] {
            let offset = step as f32 * std::f32::consts::FRAC_PI_8;
            if let Some(lift) = scenery.opening(subject, subject.look, yaw + offset, elevation, 0.)
            {
                self.orbit_offset = offset;
                self.goal = lift;
                self.lift = lift;
                return;
            }
        }
    }

    pub fn look(&self, subject: &Subject) -> V {
        // Ease into a framing limit during a dash. Keep the spring itself
        // free of clamps so it can decelerate smoothly when the fish stops.
        let lag = self.anchor - subject.look;
        let limit = (0.135 - 0.025 * self.peck_hold()) * subject.distance;
        let ratio2 = lag.dot(lag) / (limit * limit);
        // Smooth maximum of 1 and |lag| / limit. The eighth power
        // leaves small movements almost entirely to the spring.
        subject.look + lag / (1. + ratio2.powi(4)).powf(0.125)
    }

    fn peck_hold(&self) -> f32 {
        (self.hold / 0.18).min(1.)
    }

    // A manual zoom slides the aim point from the body to the cheek.
    // Apply just that displacement immediately, even with the clock stopped.
    pub fn reframe(&mut self, target: V) {
        self.anchor = target + (self.anchor - self.target);
        self.target = target;
    }

    pub fn yaw(&self, requested: f32) -> f32 {
        requested + self.heading + self.orbit_offset
    }

    pub fn elevation(&self, requested: f32) -> f32 {
        requested + self.lift
    }

    // A vertical drag starts at the visible angle, even during a lift.
    pub fn take_lift(&mut self) -> f32 {
        self.goal = 0.;
        self.obstructed = 0.;
        std::mem::take(&mut self.lift)
    }

    pub fn sample(mut self, time: f64, subject: &Subject) -> Self {
        let dt = (time - self.time) as f32;
        if dt <= 0. {
            return self;
        }
        self.time = time;
        // A critically damped spring in world space lets the animal move
        // first. Integrate the spring analytically, also for partial ticks.
        // Ease the response during a peck so the food stays in frame.
        self.hold = if subject.pecking {
            0.48
        } else {
            (self.hold - dt).max(0.)
        };
        // Aim at the midpoint of this interval to avoid giving the
        // end-of-tick pose a full tick's head start. Tighten gradually
        // before a fast swimmer reaches the framing limit.
        let aim = self.target.lerp(subject.look, 0.5);
        self.target = subject.look;
        let error = self.anchor - aim;
        let offset2 = error.dot(error) / subject.distance.powi(2);
        let rate = (4.6 - 1.6 * self.peck_hold() + 430. * offset2).min(19.);
        let step = (self.velocity + error * rate) * dt;
        let decay = (-rate * dt).exp();
        self.anchor = aim + (error + step) * decay;
        self.velocity = (self.velocity - step * rate) * decay;

        // Only shrimp gently steer the camera. For fish the initial
        // broadside is a world-space bearing, even during a U-turn.
        if subject.follow_heading {
            let delta = shortest(subject.heading - self.heading);
            self.heading += delta * -(-3. * dt).exp_m1();
        }

        // Interpolate towards the last committed goal. A decision made
        // at this tick affects the next interval, never the one just drawn.
        let rate = if self.goal > self.lift { 5. } else { 2.5 };
        let change = (self.goal - self.lift) * -(-rate * dt).exp_m1();
        self.lift += change.clamp(-0.48 * dt, 0.80 * dt);
        self
    }

    pub fn advance(
        &mut self,
        time: f64,
        subject: &Subject,
        yaw: f32,
        elevation: f32,
        scenery: &Scenery,
    ) {
        let dt = (time - self.time) as f32;
        *self = self.sample(time, subject);
        let yaw = self.yaw(yaw);
        let look = self.look(subject);
        // Ignore brief crossings. Once raised, keep the chosen opening
        // until the original sight line has stayed clear for a while.
        if scenery.obstruction(subject, look, yaw, elevation) >= 2 {
            self.clear = 0.;
            self.obstructed += dt;
            if self.obstructed >= 0.18
                && scenery.obstruction(subject, look, yaw, elevation + self.goal) >= 2
                && let Some(lift) = scenery.opening(subject, look, yaw, elevation, self.goal)
            {
                self.goal = lift;
            }
        } else {
            self.obstructed = 0.;
            self.goal = self.goal.min(self.lift);
            self.clear += dt;
            if self.clear > 0.45 {
                self.goal = 0.;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    fn subject() -> Subject {
        Subject {
            look: V::default(),
            pecking: false,
            eye: V(0., 0.04, 0.),
            mouth: V(0.08, 0., 0.),
            heading: 0.,
            distance: 1.,
            follow_heading: false,
            focus_margin: 0.2,
        }
    }

    #[test]
    fn the_camera_eases_into_a_swim_and_coasts_to_rest_in_all_three_axes() {
        let mut shot = subject();
        let mut follow = Follow::new(0., &shot);
        let end = V(0.08, -0.04, 0.06);
        for i in 1..=16 {
            shot.look = end * (i as f32 / 16.);
            follow = follow.sample(i as f64 / 32., &shot);
            let aim = follow.look(&shot);
            if i == 1 {
                assert!(aim.len() < 0.02 * shot.look.len());
            }
            assert!(aim.0 < shot.look.0 && aim.1 > shot.look.1 && aim.2 < shot.look.2);
        }
        let stopped = follow.look(&shot);
        assert!(stopped.len() > 0.02 && (end - stopped).len() > 0.02);
        let mut last = (end - stopped).len();
        for i in 17..=96 {
            follow = follow.sample(i as f64 / 32., &shot);
            let remaining = (end - follow.look(&shot)).len();
            assert!(remaining <= last + 1e-6);
            last = remaining;
        }
        assert!(last < 1e-4 && follow.velocity.len() < 1e-4);
    }

    #[test]
    fn a_dash_stays_bounded_at_every_zoom_and_a_cut_resets_momentum() {
        for distance in [0.44, 1., 4.2] {
            let mut shot = subject();
            shot.distance = distance;
            let mut follow = Follow::new(0., &shot);
            for i in 1..=90 {
                shot.look = V((i as f32 * 0.18).sin(), 0., 0.);
                follow = follow.sample(i as f64 / 32., &shot);
                assert!((follow.look(&shot) - shot.look).len() <= 0.136 * distance);
            }
            shot.look = V(2., 1., -1.);
            let cut = Follow::new(follow.time, &shot);
            assert_eq!(cut.sample(follow.time + 0.1, &shot).look(&shot), shot.look);
        }
    }

    #[test]
    fn pecking_leaves_room_for_the_fish_to_move_then_resumes_tracking() {
        let mut shot = subject();
        let mut follow = Follow::new(0., &shot);
        shot.pecking = true;
        follow = follow.sample(0.1, &shot);
        shot.pecking = false;
        shot.look = V(-0.06, 0., 0.);
        follow = follow.sample(0.2, &shot);
        assert!(follow.look(&shot).len() < 0.02);
        shot.look = V(-0.3, 0., 0.);
        follow = follow.sample(0.3, &shot);
        assert!((follow.look(&shot) - shot.look).len() <= 0.11);
        follow = follow.sample(0.45, &shot);
        let next = follow.sample(0.450001, &shot);
        assert!((next.look(&shot) - follow.look(&shot)).len() < 1e-5);
        follow = follow.sample(0.7, &shot);
        assert!((follow.look(&shot) - shot.look).len() < 0.11);
        follow = follow.sample(2.5, &shot);
        assert!((follow.look(&shot) - shot.look).len() < 1e-4);
    }

    #[test]
    fn a_turn_stays_in_frame_without_steering_the_lens() {
        let mut shot = subject();
        shot.heading = 3.1;
        let mut follow = Follow::new(0., &shot);
        let bearing = follow.yaw(0.26);
        for i in 1..=160 {
            shot.heading = shortest(3.1 + i as f32 * 0.05);
            follow = follow.sample(i as f64 / 32., &shot);
            assert_eq!(follow.yaw(0.26), bearing);
        }
        assert!((follow.yaw(0.46) - bearing - 0.2).abs() < 1e-6);
    }

    #[test]
    fn shrimp_still_ease_through_wrap() {
        let mut shot = subject();
        shot.follow_heading = true;
        shot.heading = 3.1;
        let follow = Follow::new(0., &shot);
        shot.heading = -3.1;
        let follow = follow.sample(1. / 32., &shot);
        assert!(follow.heading > 3.1);
        assert!(shortest(shot.heading - follow.sample(2., &shot).heading).abs() < 0.001);
    }

    #[test]
    fn acquiring_a_hidden_subject_finds_a_side_view_without_advancing_time() {
        let mut mesh = Mesh::default();
        let leaf = Skin::new(3, V::UP);
        mesh.patch(1, 1, |u, v| {
            leaf.v(V(u * 0.6 - 0.3, v - 0.1, 0.5), V::UP, u, v, 0.)
        });
        let scenery = Scenery::new(&mesh);
        let shot = subject();
        let mut follow = Follow::new(3., &shot);
        assert_eq!(scenery.obstruction(&shot, shot.look, 0., 0.), 3);
        follow.acquire(&shot, 0., 0., &scenery);
        assert_eq!(follow.time, 3.);
        assert_ne!(follow.yaw(0.), 0.);
        assert_eq!(
            scenery.obstruction(&shot, shot.look, follow.yaw(0.), follow.elevation(0.)),
            0
        );
    }

    #[test]
    fn lift_waits_for_a_persistent_obstruction_then_restores_the_angle() {
        let mut mesh = Mesh::default();
        let branch = Skin::new(2, V::UP);
        mesh.patch(1, 1, |u, v| {
            branch.v(V(u - 0.5, 0.30 * v - 0.15, 0.50), V::UP, u, v, 0.)
        });
        let scenery = Scenery::new(&mesh);
        let shot = subject();
        let mut follow = Follow::new(0., &shot);
        let mut tick = 0;
        let mut step = |follow: &mut Follow, yaw: f32, count| {
            for _ in 0..count {
                tick += 1;
                follow.advance(tick as f64 / 32., &shot, yaw, 0., &scenery);
            }
        };
        step(&mut follow, 0., 4);
        step(&mut follow, 2., 8);
        assert_eq!(follow.lift, 0.);
        step(&mut follow, 0., 48);
        let lift = follow.elevation(0.);
        assert!(lift > 0. && !scenery.blocked(shot.mouth, V(0., lift.sin(), lift.cos())));
        let mut manual = follow;
        assert_eq!(manual.take_lift(), lift);
        assert_eq!(manual.elevation(lift), lift);
        step(&mut follow, 2., 8);
        assert!((follow.lift - lift).abs() < 0.01);
        step(&mut follow, 2., 112);
        assert!(follow.lift < 0.001);
    }
}
