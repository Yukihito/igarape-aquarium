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

    fn obstruction(&self, subject: &Subject, yaw: f32, elevation: f32) -> usize {
        let (s, c) = yaw.sin_cos();
        let (e, k) = elevation.sin_cos();
        let camera = subject.look + V(s * k, e, c * k) * subject.distance;
        [subject.mouth, subject.eye, subject.look]
            .into_iter()
            .filter(|&p| self.blocked(p, camera))
            .count()
    }

    // Leave steep overhead views to an explicit drag.
    fn opening(&self, subject: &Subject, yaw: f32, elevation: f32, min_lift: f32) -> Option<f32> {
        [0., 0.15, 0.29, 0.45, 0.64].into_iter().find(|&lift| {
            lift >= min_lift
                && (lift == 0. || elevation + lift <= 1.)
                && self.obstruction(subject, yaw, elevation + lift) == 0
        })
    }
}

pub struct Subject {
    pub look: V,
    pub pecking: bool,
    pub mouth: V,
    pub eye: V,
    pub heading: f32,
    pub speed_limit: Option<f32>,
    pub distance: f32,
    pub focus_margin: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Follow {
    pub time: f64,
    anchor: Option<V>,
    hold: f32,
    heading: f32,
    orbit_offset: f32,
    speed: f32,
    obstructed: f32,
    clear: f32,
    goal: f32,
    lift: f32,
}

impl Follow {
    pub fn new(time: f64, heading: f32) -> Self {
        Self {
            time,
            heading,
            ..Self::default()
        }
    }

    // A cut to another animal has no previous shot to ease out of.
    // Find a clear angle now, even if the simulation clock is paused.
    pub fn acquire(&mut self, subject: &Subject, yaw: f32, elevation: f32, scenery: &Scenery) {
        let yaw = yaw + self.heading;
        if scenery.obstruction(subject, yaw, elevation) < 2 {
            return;
        }
        // A leaf directly over the animal can block every vertical
        // opening. Try both sides without changing the user's orbit for
        // the next selection. Keep this offset stable throughout the shot.
        for step in [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6, 7, -7, 8] {
            let offset = step as f32 * std::f32::consts::FRAC_PI_8;
            if let Some(lift) = scenery.opening(subject, yaw + offset, elevation, 0.) {
                self.orbit_offset = offset;
                self.goal = lift;
                self.lift = lift;
                return;
            }
        }
    }

    pub fn look(&self, subject: &Subject) -> V {
        self.anchor.unwrap_or(subject.look)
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
        // Let the head withdraw and return within the frame instead of
        // transferring each short stroke to the background and the food.
        self.hold = if subject.pecking {
            0.48
        } else {
            (self.hold - dt).max(0.)
        };
        self.anchor = (self.hold > 0.).then(|| {
            let lag = self.look(subject) - subject.look;
            let limit = subject.distance * 0.11;
            // Fade the remaining lag by elapsed time, including fractional
            // draws between camera ticks.
            let fade = self.hold.min(0.18) / (self.hold + dt).min(0.18);
            let retain = (-2.4 * dt).exp() * fade;
            subject.look + lag * (retain * limit / lag.len().max(limit))
        });
        // Let the animal turn within the shot. Small reversals have little
        // leverage; larger turns ease into a bounded pan and coast to rest.
        let delta = shortest(subject.heading - self.heading);
        if let Some(limit) = subject.speed_limit {
            let gain = 1.0 + 1.4 * (delta.abs() / 0.45).min(1.);
            let target = (delta * gain).clamp(-limit, limit);
            self.speed += (target - self.speed) * -(-6. * dt).exp_m1();
            self.heading += self.speed * dt;
        } else {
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
        // Ignore brief crossings. Once raised, keep the chosen opening
        // until the original sight line has stayed clear for a while.
        if scenery.obstruction(subject, yaw, elevation) >= 2 {
            self.clear = 0.;
            self.obstructed += dt;
            if self.obstructed >= 0.18
                && scenery.obstruction(subject, yaw, elevation + self.goal) >= 2
                && let Some(lift) = scenery.opening(subject, yaw, elevation, self.goal)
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
            speed_limit: Some(1.08),
            focus_margin: 0.2,
        }
    }

    #[test]
    fn pecking_leaves_room_for_the_fish_to_move_then_resumes_tracking() {
        let mut shot = subject();
        let mut follow = Follow::new(0., 0.);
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
        assert_eq!(follow.look(&shot), shot.look);
    }

    #[test]
    fn pan_eases_through_wrap_and_reversal_without_an_instant_flip() {
        let mut shot = subject();
        let mut follow = Follow::new(0., 3.1);
        shot.heading = -3.1;
        follow = follow.sample(1. / 32., &shot);
        assert!(follow.heading > 3.1);
        let mut previous = follow.speed;
        for i in 2..=160 {
            shot.heading = if i < 32 { -1. } else { 2. };
            follow = follow.sample(i as f64 / 32., &shot);
            assert!(follow.speed.abs() <= 1.08);
            assert!((follow.speed - previous).abs() < 0.4);
            previous = follow.speed;
        }
        assert!(shortest(shot.heading - follow.heading).abs() < 0.02);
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
        let mut follow = Follow::new(3., 0.);
        assert_eq!(scenery.obstruction(&shot, 0., 0.), 3);
        follow.acquire(&shot, 0., 0., &scenery);
        assert_eq!(follow.time, 3.);
        assert_ne!(follow.yaw(0.), 0.);
        assert_eq!(
            scenery.obstruction(&shot, follow.yaw(0.), follow.elevation(0.)),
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
        let mut follow = Follow::new(0., 0.);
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
