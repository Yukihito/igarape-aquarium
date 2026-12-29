//! Foot contacts live in tank coordinates. The rendered hip is solved against
//! the same contact after interpolating the body, even between simulation ticks.
mod swim;

use super::{
    COUNT, SHRIMP, ShrimpProfile,
    antennae::{Bend, Search},
    refuge::{RefugeMap, radius},
    retreat::{Passage, Reservation, Supper},
};
#[cfg(test)]
use crate::habitat::sand_height;
use crate::{
    aquarium::angles::{shortest, sin_cos},
    food::{Eater, Food, Grain},
    habitat::{Floor, bed},
    math::V,
    mesh::Pose,
};
use std::f32::consts::PI;

pub(super) use crate::abi::{JOINTS, LEGS};
const SUBSTEPS: usize = 4;
pub type LegRig = [crate::abi::ShrimpRig; COUNT];

#[derive(Clone, Copy, Default)]
struct FeedingPose {
    grain: V,
    weight: f32,
    grip: f32,
    radius: f32,
}

enum Target {
    Roam,
    Grain(V),
    Eat,
    Carry(V),
}

pub(super) fn world_point(p: V, pose: &Pose) -> V {
    let [x, y, z, scale] = pose.center;
    V(x, y, z) + world_vector(p, pose) * scale
}
fn shell_coordinates(p: V, pose: &Pose) -> V {
    let [x, y, z, scale] = pose.center;
    let d = (p - V(x, y, z)) / scale;
    V(
        d.dot(world_vector(V(1., 0., 0.), pose)),
        d.dot(world_vector(V::UP, pose)),
        d.dot(world_vector(V(0., 0., 1.), pose)),
    )
}

fn approach(current: f32, target: f32, limit: f32) -> f32 {
    current + (target - current).clamp(-limit, limit)
}

fn hip(i: usize) -> V {
    let side = if i < 3 { -1. } else { 1. };
    V(0.095 - 0.073 * (i % 3) as f32, 0.190, side * 0.051)
}

fn ground_foot(floor: &Floor, i: usize, centre: V, yaw: f32, scale: f32) -> V {
    let h = hip(i);
    let (s, c) = sin_cos(yaw);
    let x = h.0 - 0.015 - 0.061 * (i % 3) as f32;
    let z = h.2.signum() * 0.228;
    let xw = centre.0 + scale * (x * c - z * s);
    let zw = centre.2 + scale * (x * s + z * c);
    V(xw, floor.height(V(xw, 0., zw)) + 0.003 * scale, zw)
}

// Fit the broad slope beneath the animal, not the facet under a single toe.
// A chip may lift one leg without tipping the entire carapace onto its edge.
struct Stance {
    rise: f32,
    pitch: f32,
    roll: f32,
}
fn stance(floor: &Floor, p: V, forward: V, scale: f32) -> Stance {
    let along = forward * (0.27 * scale);
    let across = V(-forward.2, 0., forward.0) * (0.20 * scale);
    let row = |centre: V| [centre - across, centre, centre + across].map(|q| floor.height(q));
    let [rear, mid, front] = [p - along, p, p + along].map(row);
    let average = |r: [f32; 3]| (r[0] + 2. * r[1] + r[2]) * 0.25;
    let rise = average([average(rear), average(mid), average(front)]) - bed(p.0, p.2);
    let side = |i: usize| average([rear[i], mid[i], front[i]]);
    Stance {
        rise: rise.max(mid[1] - bed(p.0, p.2) - 0.055 * scale),
        pitch: ((average(front) - average(rear)) / (0.54 * scale))
            .atan()
            .clamp(-0.48, 0.48),
        roll: ((side(0) - side(2)) / (0.40 * scale))
            .atan()
            .clamp(-0.40, 0.40),
    }
}

pub(super) fn world_vector(p: V, pose: &Pose) -> V {
    let (r, k) = sin_cos(pose.breathing[0]);
    let (s, c) = sin_cos(pose.attitude[1]);
    let (y, h) = sin_cos(pose.attitude[0]);
    let up = p.1 * k - p.2 * r;
    let side = p.1 * r + p.2 * k;
    let x = p.0 * c - up * s;
    V(x * h - side * y, p.0 * s + up * c, x * y + side * h)
}

fn joints(floor: &Floor, pose: &Pose, leg: usize, toe: V, fold: f32) -> [[f32; 4]; JOINTS] {
    let [x, y, z, scale] = pose.center;
    let hip = V(x, y, z) + world_vector(hip(leg), pose) * scale;
    let side = if leg < 3 { -1. } else { 1. };
    // The terminal segment trails once the toe has left its foothold.
    let link = V(-0.030, 0.025, -side * 0.012);
    let digit = if fold > 0. {
        link.lerp(V(0.034, 0.019, -side * 0.012), fold).unit() * link.len()
    } else {
        link
    };
    let mut ankle = toe + world_vector(digit, pose) * scale;
    // Fold the last joint upright against a chip's edge. Keep the toe
    // planted and the distal link at its original length.
    let link = ankle - toe;
    for t in [0.5, 1.] {
        let q = toe.lerp(ankle, t);
        let gap = floor.height(q) + scale * 0.006 - q.1;
        if gap > 0. {
            let bent = ankle - toe + V::UP * (gap / t);
            ankle = toe + bent.unit() * link.len();
        }
    }
    if ankle.1 < floor.height(ankle) + scale * 0.006 {
        ankle = toe + V::UP * link.len();
    }
    let chord = ankle - hip;
    let d = chord.len().max(0.00001);
    let axis = chord / d;
    let pole = world_vector(
        V(
            -0.80 + 0.82 * fold,
            0.36 - 0.82 * fold,
            side * (0.55 + 0.28 * fold),
        ),
        pose,
    );
    let bend = (pole - axis * pole.dot(axis)).unit();
    let length = 0.184 * scale;
    let half = d * 0.5;
    let knee = hip + axis * half + bend * (length * length - half * half).max(0.).sqrt();
    [hip, knee, ankle, toe].map(|p| [p.0, p.1, p.2, 0.])
}

#[derive(Clone, Copy, Default)]
struct Sample {
    track: V,
    rise: f32,
    pose: Pose,
    toes: [V; LEGS],
    fold: [f32; LEGS],
    feeding: FeedingPose,
    feelers: [Bend; crate::abi::FEELERS],
}

// A short transfer between feeding sites. Store its destination at takeoff
// so losing a grain to another animal cannot snap a swimmer back to the bed.
#[derive(Clone, Copy)]
struct Swim {
    start: Sample,
    end: V,
    elapsed: f32,
    duration: f32,
    height: f32,
    probing: [f32; 2],
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Walker {
    position: V,
    swim: Option<Swim>,
    patch_offset: V,
    relocation_in: f32,
    yaw: f32,
    speed: f32,
    turn: f32,
    passing_side: f32,
    route: f32,
    rest: f32,
    supper: Option<Supper>,
    meal: Option<usize>,
    group: usize,
    swing: f32,
    duration: f32,
    from: [V; LEGS],
    land: [V; LEGS],
    clearance: [f32; LEGS],
    search: Search,
    samples: [Sample; SUBSTEPS + 1],
}

impl Walker {
    fn new(patch: &ShrimpProfile, floor: &Floor) -> Self {
        let angle = patch.phase;
        let position = Self::waypoint(patch, angle);
        let (s, c) = sin_cos(angle);
        let yaw = (-0.28 * s).atan2(0.54 * c);
        let (s, c) = sin_cos(yaw);
        let support = stance(floor, position, V(c, 0., s), patch.scale);
        let toes = std::array::from_fn(|i| ground_foot(floor, i, position, yaw, patch.scale));
        let search = Search::new(patch.pattern);
        let sample = Sample {
            feelers: search.initial(),
            feeding: FeedingPose::default(),
            track: position,
            rise: support.rise,
            toes,
            fold: [0.; LEGS],
            pose: Pose {
                center: [
                    position.0,
                    bed(position.0, position.2) + support.rise + 0.012 * patch.scale,
                    position.2,
                    patch.scale,
                ],
                attitude: [yaw, support.pitch, angle, 0.],
                breathing: [support.roll, 0., 0., 0.],
                ..Pose::default()
            },
        };
        Self {
            position,
            swim: None,
            patch_offset: V::default(),
            relocation_in: 8. + patch.phase * 2.6,
            yaw,
            speed: 0.,
            turn: 0.,
            passing_side: 0.,
            route: angle + 1.30,
            rest: 0.12 + 0.19 * angle,
            supper: None,
            meal: None,
            group: 0,
            swing: 1.,
            duration: 0.16,
            from: toes,
            land: toes,
            clearance: [0.; LEGS],
            search,
            samples: [sample; SUBSTEPS + 1],
        }
    }
    fn reservation(&self, scale: f32) -> Reservation {
        Reservation::new(
            self.position,
            self.swim.map(|s| s.end),
            radius(scale),
            self.supper.as_ref(),
        )
    }

    fn handle_food(
        &mut self,
        floor: &Floor,
        sub: usize,
        h: f32,
        meal: Option<(usize, Grain)>,
        food: &mut Food,
    ) {
        let pose = self.samples[sub].pose;
        if self.supper.is_none()
            && self.swim.is_none()
            && let Some((id, g)) = meal
            && let Some(radius) = food.grasp(
                id,
                world_point(V(0.31, 0.025, 0.), &pose),
                0.045 * pose.center[3],
            )
        {
            self.supper = Some(Supper::new(id, g.p, radius));
        }
        if let Some(m) = &mut self.supper {
            let before = self.samples[sub - 1].feeding;
            let mut grip = before.grip;
            let carrying = m.target().is_some();
            m.progress(self.position, self.swim.is_some(), h);
            if carrying {
                grip = approach(grip, 1., 3.5 * h);
                let clasp = world_point(V(0.317, 0.096, 0.), &pose);
                m.point = m.point.lerp(clasp, if grip >= 1. { 1. } else { 0.32 });
            } else if m.site().is_some() || grip > 0. {
                grip = approach(grip, 0., 2. * h);
                let mut resting = world_point(V(0.32, 0., 0.), &pose);
                resting.1 = floor.height(resting) + 0.6 * m.start_radius;
                m.point = m.point.lerp(resting, 1. - (-7. * h).exp());
            }
            let radius = m.radius();
            if m.target().is_none() && grip < 0.01 {
                m.point.1 = floor.height(m.point) + radius * 0.60;
            }
            self.samples[sub].feeding = FeedingPose {
                grain: m.point,
                radius,
                grip,
                weight: smooth(m.eaten / 0.32) * smooth((m.duration - m.eaten) / 0.32),
            };
            Supper::update_grain(&mut self.supper, food);
            if self.supper.is_none() {
                self.meal = None;
            }
        }
    }
    fn waypoint(patch: &ShrimpProfile, angle: f32) -> V {
        let (s, c) = sin_cos(angle);
        V(patch.x + 0.54 * s, 0., patch.z + 0.28 * c)
    }

    // An entire grazing circuit must fit beside low branches and rocks.
    // Slide the destination towards the open channel before taking off.
    fn grazing_offset(patch: &ShrimpProfile, map: &RefugeMap) -> V {
        let x = if patch.x > 1.0 { -1.52 } else { 1.52 };
        let z = 1.35 + 0.18 * patch.phase.cos();
        let room = radius(patch.scale);
        let lateral = patch.x + x;
        for i in 0..=(lateral.abs() / 0.10).ceil() as usize {
            let shift = lateral.signum() * (0.10 * i as f32).min(lateral.abs());
            let offset = V(x - shift, 0., z);
            if map.solid_clearance(V(patch.x, 0., patch.z) + offset) >= room
                && (0..16).all(|j| {
                    let point = Self::waypoint(patch, j as f32 * PI / 8.) + offset;
                    map.solid_clearance(point) >= room
                })
            {
                return offset;
            }
        }
        V::default()
    }

    fn swim_step(
        &mut self,
        map: &RefugeMap,
        mut trip: Swim,
        patch: &ShrimpProfile,
        time: f32,
        dt: f32,
        sub: usize,
    ) {
        let floor = &map.floor;
        trip.elapsed = (trip.elapsed + dt).min(trip.duration);
        let t = trip.elapsed / trip.duration;
        let scale = patch.scale;
        let delta = trip.end - trip.start.track;
        let p = trip.start.track + delta * smooth(t);
        let lift = (PI * t).sin().powi(2) * trip.height;
        let power = smooth(t / 0.18) * smooth((1. - t) / 0.24);
        let yaw = trip.start.pose.attitude[0]
            + shortest(delta.2.atan2(delta.0) - trip.start.pose.attitude[0]) * smooth(t / 0.25);
        let (s, c) = sin_cos(yaw);
        let forward = V(c, 0., s);
        let carry = 1. - smooth(t / 0.20);
        let settle = smooth((t - 0.76) / 0.24);
        let landing = stance(floor, trip.end, forward, scale);
        let rise = carry * trip.start.rise + settle * landing.rise;
        let altitude = bed(p.0, p.2) + scale * 0.012 + lift + rise;
        let pose = Pose {
            center: [
                p.0,
                altitude
                    + carry
                        * (trip.start.pose.center[1]
                            - bed(trip.start.track.0, trip.start.track.2)
                            - trip.start.rise
                            - scale * 0.012),
                p.2,
                scale,
            ],
            attitude: [
                yaw,
                carry * trip.start.pose.attitude[1]
                    + settle * landing.pitch
                    + 0.27 * (2. * PI * t).sin(),
                time * 6.3 + patch.phase * 3.1,
                power,
            ],
            breathing: [
                carry * trip.start.pose.breathing[0] + settle * landing.roll,
                carry * trip.start.pose.breathing[1],
                carry * trip.start.pose.breathing[2] + (1. - carry) * (0.035 + power * 0.07),
                carry * trip.start.pose.breathing[3] + 0.12 * power,
            ],
            ..Pose::default()
        };
        let (toes, fold) = trip.feet(map, &pose, patch.phase, dt);
        self.position = p;
        self.yaw = yaw;
        self.samples[sub] = Sample {
            feelers: self.samples[sub - 1].feelers,
            feeding: FeedingPose::default(),
            track: V(p.0, lift, p.2),
            rise,
            pose,
            toes,
            fold,
        };
        if trip.elapsed >= trip.duration {
            self.swim = None;
            self.land = toes;
            self.from = toes;
            self.swing = 1.;
            self.speed = 0.;
            self.turn = 0.;
            self.rest = 0.45;
        } else {
            self.swim = Some(trip);
        }
    }

    fn advance(
        &mut self,
        patch: &ShrimpProfile,
        goal: Target,
        time: f32,
        dt: f32,
        sub: usize,
        passage: &Passage,
    ) {
        if let Some(trip) = self.swim {
            self.swim_step(passage.map, trip, patch, time, dt, sub);
            return;
        }
        let scale = patch.scale;
        let floor = &passage.map.floor;
        let carrying = matches!(goal, Target::Carry(_));
        let meal = match goal {
            Target::Grain(p) | Target::Carry(p) => Some(p),
            Target::Roam | Target::Eat => None,
        };
        self.relocation_in -= dt;
        if self.relocation_in <= 0. && matches!(goal, Target::Roam) {
            self.patch_offset = if self.patch_offset.len() > 0.1 {
                V::default()
            } else {
                Self::grazing_offset(patch, passage.map)
            };
            self.relocation_in = 30. + 3. * patch.phase;
        }
        let target = meal
            .map(|p| V(p.0, 0., p.2))
            .unwrap_or_else(|| Self::waypoint(patch, self.route) + self.patch_offset);
        let mut delta = target - self.position;
        let reach = if carrying {
            0.05 * scale
        } else if meal.is_some() {
            0.29 * scale
        } else {
            0.045 * scale
        };
        let arrived = delta.len() < reach + 0.015;
        if arrived && matches!(goal, Target::Roam) && self.rest <= 0. {
            self.rest = 1.2 + 1.4 * (0.5 + 0.5 * (self.route * 2.17).sin());
            self.route += 1.2 + 0.25 * self.route.cos();
        }
        self.rest = (self.rest - dt).max(0.);
        let wait = matches!(goal, Target::Eat) || (self.rest > 0. && meal.is_none());
        // Slow down before entering another animal's turning space. If
        // the goal lies beyond it, commit to one side until the way clears.
        let ahead = self.position + delta.unit() * delta.len().min(0.35);
        let mut yield_speed = 1.;
        if !carrying
            && !wait
            && let Some(obstacle) = passage.obstacle(self.position, ahead)
        {
            let offset = self.position - obstacle.nearest(self.position);
            let room = passage.turning_room() + obstacle.radius;
            let free = ((offset.len() - room - 0.04) / 0.35).clamp(0., 1.);
            if (target - obstacle.nearest(target)).len() < room - reach {
                // Wait facing the food instead of trying to push past its owner.
                yield_speed = free;
                if meal.is_none() && free < 0.1 {
                    self.rest = 1.;
                    self.route += 1.2;
                }
            } else {
                let away = offset.unit();
                let side = V(-away.2, 0., away.0);
                if self.passing_side == 0. {
                    self.passing_side = side.dot(delta).signum();
                }
                let tangent = side * self.passing_side + away * 0.18;
                delta = tangent.lerp(delta.unit(), smooth(free)).unit() * delta.len();
                yield_speed = 0.55 + 0.45 * free;
            }
        } else {
            self.passing_side = 0.;
        }
        let angle = shortest(delta.2.atan2(delta.0) - self.yaw);
        if !wait
            && delta.len() > 1.85 * scale + if carrying { 0.63 } else { 0. }
            && angle.abs() < 0.50
            && self.swing >= 1.
            && yield_speed == 1.
        {
            // Land on the open side, then walk the final stretch beneath the leaves.
            let approach = if carrying { 0.48 * scale + 0.28 } else { reach };
            let end = target - delta.unit() * approach;
            if let Some(end) = passage.landing(self.position, end, carrying, 1.2 * scale) {
                let distance = (end - self.position).len();
                let trip = Swim {
                    start: self.samples[sub - 1],
                    end,
                    elapsed: 0.,
                    probing: [0.; 2],
                    duration: 1.20 + distance / (1.20 * scale),
                    height: (distance * 0.43).clamp(0.38, 0.94),
                };
                self.swim_step(passage.map, trip, patch, time, dt, sub);
                return;
            }
        }
        let turn_target = if wait || delta.len() < 0.012 {
            0.
        } else {
            (angle * 4.3).clamp(-2.05, 2.05)
        };
        self.turn = approach(self.turn, turn_target, dt * 6.0);
        self.yaw = shortest(self.yaw + self.turn * dt);
        let cruise = (if carrying {
            0.72
        } else if meal.is_some() {
            0.44
        } else {
            0.32
        }) * scale;
        let target_speed = if wait {
            0.
        } else {
            yield_speed
                * cruise.min(((delta.len() - reach) * 2.).max(0.))
                * angle.cos().max(0.).powi(2)
                / (1. + 0.33 * self.turn.abs())
        };
        let old_speed = self.speed;
        self.speed = approach(
            self.speed,
            target_speed,
            dt * scale * if target_speed > self.speed { 0.75 } else { 1.3 },
        );
        let (s, c) = sin_cos(self.yaw);
        let forward = V(c, 0., s);
        let next = self.position + forward * (self.speed * dt);
        if passage.can_walk(self.position, next, carrying) {
            self.position = next;
        } else {
            self.speed = 0.;
        }

        // Alternate two sets of three supporting legs. The next set lifts
        // only after the other has landed and the stance has used its reach.
        if self.swing >= 1. {
            let next = 1 - self.group;
            let wants_step = (next..LEGS).step_by(2).any(|i| {
                let neutral = ground_foot(floor, i, self.position, self.yaw, scale);
                (neutral - self.land[i]).len() > 0.061 * scale
            });
            if wants_step {
                self.group = next;
                self.swing = 0.;
                self.duration = (0.23 - 0.17 * (self.speed / scale) - 0.028 * self.turn.abs())
                    .clamp(0.13, 0.23);
                let lead = self.duration * 1.18;
                for i in (next..LEGS).step_by(2) {
                    self.from[i] = self.land[i];
                    self.land[i] = ground_foot(
                        floor,
                        i,
                        self.position + forward * (self.speed * lead),
                        self.yaw + self.turn * lead,
                        scale,
                    );
                    // Anticipate the crest before lifting, even if the start
                    // and end of the swing are on opposite sides of a stone.
                    let mut ridge = 0_f32;
                    for u in [0.2, 0.4, 0.6, 0.8] {
                        let q = self.from[i].lerp(self.land[i], u);
                        ridge = ridge.max(floor.height(q) - q.1);
                    }
                    self.clearance[i] = 0.060 * scale + ridge.min(0.09 * scale);
                }
            }
        }
        self.swing = (self.swing + dt / self.duration).min(1.);
        let u = self.swing;
        let arc = (PI * u).sin().max(0.);
        let mut toes = self.land;
        if u < 1. {
            for i in (self.group..LEGS).step_by(2) {
                let u = ((u - 0.07 * (2 - i % 3) as f32) / 0.86).clamp(0., 1.);
                let lift = (PI * u).sin().max(0.);
                let p = self.from[i].lerp(self.land[i], u * u * (3. - 2. * u));
                toes[i] = V(
                    p.0,
                    (p.1 + self.clearance[i] * lift * lift).max(floor.height(p) + scale * 0.003),
                    p.2,
                );
            }
        }
        let shifted = if self.group == 0 {
            arc * arc
        } else {
            -arc * arc
        };
        let activity = (self.speed / (0.30 * scale) + self.turn.abs() * 0.28).min(1.);
        let p = self.position + V(-s, 0., c) * (0.012 * scale * shifted);
        let support = stance(floor, self.position, forward, scale);
        let last = self.samples[sub - 1].rise;
        let rise = last + (support.rise - last) * (1. - (-14. * dt).exp());
        let previous = self.samples[sub - 1].pose;
        let roll = support.roll + 0.055 * shifted + 0.025 * self.turn;
        let pitch =
            support.pitch + 0.020 * arc * arc - 0.050 * (self.speed - old_speed) / (dt * scale);
        let brake = ((old_speed - self.speed) / (dt * scale)).clamp(0., 1.);
        // A short adjustment at rest and a trailing bend on turns; the
        // abdomen and tail fan relax over a longer interval than the legs.
        let tuck = (0.5 + 0.5 * (time * 1.57 + patch.phase * 2.).sin()).powi(12);
        let tail_lift = 0.035 + 0.09 * activity + 0.17 * brake + 0.20 * tuck;
        let response = 1. - (-6. * dt).exp();
        let ease = |a: f32, b: f32| a + (b - a) * response;
        self.samples[sub] = Sample {
            feelers: self.samples[sub - 1].feelers,
            feeding: FeedingPose::default(),
            track: self.position,
            rise,
            toes,
            fold: [0.; LEGS],
            pose: Pose {
                center: [
                    p.0,
                    bed(p.0, p.2) + rise + scale * (0.012 + 0.014 * arc * arc),
                    p.2,
                    scale,
                ],
                attitude: [
                    self.yaw,
                    ease(previous.attitude[1], pitch),
                    time * 6.3 + patch.phase * 3.1,
                    0., // No rowing while the walking legs support the animal.
                ],
                breathing: [
                    ease(previous.breathing[0], roll),
                    ease(previous.breathing[1], self.turn * 0.20),
                    ease(previous.breathing[2], tail_lift),
                    ease(
                        previous.breathing[3],
                        0.24 * brake + 0.13 * self.turn.abs() + 0.20 * tuck,
                    ),
                ],
                ..Pose::default()
            },
        };
    }
}

pub struct Foragers {
    walkers: [Walker; COUNT],
    map: RefugeMap,
}
impl Foragers {
    pub fn new(mesh: &crate::mesh::Mesh) -> Self {
        let map = RefugeMap::from_mesh(mesh);
        Self {
            walkers: std::array::from_fn(|i| Walker::new(&SHRIMP[i], &map.floor)),
            map,
        }
    }
    pub fn reset(&mut self) {
        self.walkers = std::array::from_fn(|i| Walker::new(&SHRIMP[i], &self.map.floor));
    }
    pub fn meals(&self) -> [Option<usize>; COUNT] {
        self.walkers
            .each_ref()
            .map(|w| w.supper.as_ref().map(|m| m.id))
    }
    pub fn floor(&self) -> &Floor {
        &self.map.floor
    }
    pub fn feeding_spot(&self, index: usize) -> V {
        let w = &self.walkers[index];
        let p = w.swim.map_or(w.position, |trip| trip.end)
            + V(w.yaw.cos(), 0., w.yaw.sin()) * (0.32 * SHRIMP[index].scale);
        V(p.0, self.floor().height(p) + 0.20, p.2)
    }

    pub fn step(
        &mut self,
        time: f32,
        dt: f32,
        food: &mut Food,
        fish: impl Iterator<Item = (V, V)> + Clone,
    ) {
        // Snapshot everyone before any walker moves; a rival closing on the
        // exposed food matters just as much as a fish descending towards it.
        let neighbours = self.walkers.each_ref().map(|w| {
            let a = w.samples[0].pose.center;
            let b = w.samples[SUBSTEPS].pose.center;
            let p = V(b[0], b[1], b[2]);
            (p, (p - V(a[0], a[1], a[2])) / dt)
        });
        let mut reservations: [_; COUNT] =
            std::array::from_fn(|i| self.walkers[i].reservation(SHRIMP[i].scale));
        for (i, (w, patch)) in self.walkers.iter_mut().zip(SHRIMP).enumerate() {
            let p = w.position;
            let meal = if w.supper.is_none() {
                food.target(
                    Eater::Shrimp,
                    V(p.0, bed(p.0, p.2), p.2),
                    4.8,
                    w.meal,
                    |g| {
                        g.settled
                            && w.swim
                                .is_none_or(|trip| (V(g.p.0, 0., g.p.2) - trip.end).len() < 0.40)
                    },
                )
            } else {
                None
            };
            w.meal = meal.map(|(id, _)| id);
            w.samples[0] = w.samples[SUBSTEPS];
            let rivals = neighbours
                .iter()
                .enumerate()
                .filter(|(j, _)| i != *j)
                .map(|(_, n)| *n);
            let passage = Passage::new(&self.map, radius(patch.scale), &reservations, i);
            if let Some(m) = &mut w.supper {
                m.find_cover(w.position, rivals.chain(fish.clone()), &passage);
            }
            let h = dt / SUBSTEPS as f32;
            for sub in 1..=SUBSTEPS {
                let destination = match &w.supper {
                    Some(m) => m.target().map_or(Target::Eat, Target::Carry),
                    None => meal.map_or(Target::Roam, |(_, g)| Target::Grain(g.p)),
                };
                w.advance(
                    patch,
                    destination,
                    time - (SUBSTEPS - sub) as f32 * h,
                    h,
                    sub,
                    &passage,
                );
                w.handle_food(&self.map.floor, sub, h, meal, food);
                let before = w.samples[sub - 1];
                let now = &mut w.samples[sub];
                let turn = shortest(now.pose.attitude[0] - before.pose.attitude[0]) / h;
                now.feelers = w.search.advance(
                    before.feelers,
                    h,
                    (turn / 2.).clamp(-1., 1.),
                    (w.speed / (0.32 * patch.scale)).min(1.),
                    now.pose.attitude[3],
                    now.feeding.weight * (1. - now.feeding.grip),
                );
            }
            // Publish the reservation before the next animal chooses on this tick.
            reservations[i] = w.reservation(patch.scale);
        }
    }

    pub fn sample(&self, blend: f32, out: &mut [Pose]) -> (LegRig, [V; COUNT]) {
        let mut rig = [crate::abi::ShrimpRig::default(); COUNT];
        let mut tracks = [V::default(); COUNT];
        let at = blend * SUBSTEPS as f32;
        let i = (at as usize).min(SUBSTEPS - 1);
        let u = at - i as f32;
        for (index, (w, pose)) in self.walkers.iter().zip(out).enumerate() {
            let (a, b) = (w.samples[i], w.samples[i + 1]);
            // Keep every steady camera anchor current for switches while
            // paused. Following shell sway would make planted feet slide.
            let p = a.track.lerp(b.track, u);
            tracks[index] = V(
                p.0,
                bed(p.0, p.2) + p.1 + a.rise + (b.rise - a.rise) * u + 0.22 * SHRIMP[index].scale,
                p.2,
            );
            *pose = a.pose;
            for k in 0..4 {
                pose.center[k] += (b.pose.center[k] - a.pose.center[k]) * u;
                pose.attitude[k] += if k == 0 {
                    shortest(b.pose.attitude[k] - a.pose.attitude[k]) * u
                } else {
                    (b.pose.attitude[k] - a.pose.attitude[k]) * u
                };
                pose.breathing[k] += (b.pose.breathing[k] - a.pose.breathing[k]) * u;
            }
            for (slot, curve) in rig[index].feelers.iter_mut().enumerate() {
                *curve = a.feelers[slot].sample(b.feelers[slot], u, slot, pose, self.floor());
            }
            let (a_feed, b_feed) = (a.feeding, b.feeding);
            let point = if a_feed.weight <= 0. {
                b_feed.grain
            } else if b_feed.weight <= 0. {
                a_feed.grain
            } else {
                a_feed.grain.lerp(b_feed.grain, u)
            };
            let local = shell_coordinates(point, pose);
            let mix = |a: f32, b: f32| a + (b - a) * u;
            // The short feeding brushes sweep the substrate independently
            // of the six supporting feet. Pass a local height for each side.
            let sweep = |side: f32| {
                let q = world_point(V(0.335, 0., side * 0.105), pose);
                ((self.floor().height(q) - q.1) / pose.center[3] + 0.014).clamp(-0.05, 0.14)
            };
            rig[index].feeding = [
                [local.0, local.1, local.2, mix(a_feed.weight, b_feed.weight)],
                [
                    mix(a_feed.grip, b_feed.grip),
                    mix(a_feed.radius, b_feed.radius) / pose.center[3],
                    sweep(-1.),
                    sweep(1.),
                ],
            ];
            for leg in 0..LEGS {
                let mut toe = a.toes[leg] + (b.toes[leg] - a.toes[leg]) * u;
                // A short ridge can lie between two swing samples.
                toe.1 = toe.1.max(self.floor().height(toe) + 0.003 * pose.center[3]);
                rig[index].walking[leg] =
                    joints(self.floor(), pose, leg, toe, mix(a.fold[leg], b.fold[leg]));
            }
        }
        (rig, tracks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_food_scatter_leaves_room_to_turn_throughout_the_approach() {
        let mut tank = crate::aquarium::Aquarium::with_habitat(&mut crate::mesh::Mesh::default());
        let mut fish = tank.poses(0.);
        // Live input follows the initial one-tick lookahead.
        tank.feed(0.);
        let mut shrimp = [Pose::default(); COUNT];
        let mut grains = [Pose::default(); crate::food::SLOTS];
        let mut closest = f32::INFINITY;
        for step in 0..60 * 8 * SUBSTEPS {
            let time = step as f64 / (crate::aquarium::RATE * SUBSTEPS as f64);
            tank.update(time, &mut fish);
            tank.sample_floor(time, &fish, &mut shrimp, &mut grains);
            for (i, a) in shrimp.iter().enumerate() {
                for b in &shrimp[..i] {
                    let [x, _, z, scale] = a.center;
                    let [bx, _, bz, other] = b.center;
                    let distance = (x - bx).hypot(z - bz) / (scale + other);
                    assert!(distance > 0.52, "shrimp {i} at {time}s, gap {distance}");
                    closest = closest.min(distance);
                }
            }
        }
        // The scene must still exercise a close encounter.
        if COUNT > 1 {
            assert!(closest < 0.85);
        }
    }

    #[test]
    fn carriers_keep_room_for_each_other_and_finish_their_meals() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let mut colony = Foragers::new(&mesh);
        let mut food = Food::default();
        let starts = [
            V(0.78, 0., 0.55),
            V(1.10, 0., 1.72),
            V(0.52, 0., -0.52),
            V(-0.12, 0., -1.62),
        ];
        let mut rivals = Vec::new();
        let participants = starts.len().min(COUNT);
        for (i, start) in starts.into_iter().take(participants).enumerate() {
            let patch = ShrimpProfile {
                x: start.0,
                z: start.2 - 0.28,
                phase: 0.,
                ..SHRIMP[i]
            };
            let w = Walker::new(&patch, &colony.map.floor);
            let claws = world_point(V(0.31, 0.025, 0.), &w.samples[0].pose);
            food.drop_wafer(claws);
            rivals.push((claws + V(-0.33, 0., 0.05), V::default()));
            colony.walkers[i] = w;
        }
        let mut settled = [false; COUNT];
        let mut simultaneous = 0;
        for tick in 1..=480 {
            food.step(0.125);
            colony.step(tick as f32 / 8., 0.125, &mut food, rivals.iter().copied());
            let mut sites: Vec<(usize, V)> = Vec::new();
            for (i, w) in colony.walkers.iter().enumerate() {
                if let Some(m) = &w.supper
                    && let Some(site) = m.site()
                {
                    let room = radius(SHRIMP[i].scale);
                    for &(j, other) in &sites {
                        let gap: V = site - other;
                        assert!(gap.len() >= room + radius(SHRIMP[j].scale));
                        for sub in 1..=SUBSTEPS {
                            let here = w.samples[sub].track;
                            let there = colony.walkers[j].samples[sub].track;
                            assert!((here - there).len() >= room + radius(SHRIMP[j].scale) - 0.03);
                        }
                    }
                    sites.push((i, site));
                    assert!(colony.map.clearance(site, false) >= room);
                    for sample in &w.samples[1..] {
                        let p = V(sample.track.0, 0., sample.track.2);
                        assert!(
                            colony.map.clearance(p, sample.track.1 > 0.01) >= room - 0.025,
                            "shrimp {i} at {p:?}"
                        );
                    }
                    settled[i] |= m.target().is_none();
                }
            }
            simultaneous = simultaneous.max(sites.len());
        }
        assert_eq!(simultaneous, participants);
        assert!(settled[..participants].iter().all(|v| *v));
        assert_eq!(food.eaten[3], participants);
    }

    #[test]
    fn a_rival_prompts_a_retreat_with_the_same_wafer_then_feeding_resumes() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let mut colony = Foragers::new(&mesh);
        let mut food = Food::default();
        assert!(food.drop_wafer(colony.feeding_spot(0)));
        let mut open = false;
        let mut carrying = false;
        let mut covered = false;
        let mut original_id = None;
        for tick in 1..=480 {
            let start = colony.walkers[0].position;
            let [x, y, z, _] = colony.walkers[1].samples[SUBSTEPS].pose.center;
            food.step(0.125);
            colony.step(tick as f32 / 8., 0.125, &mut food, std::iter::empty());
            if let Some(m) = &colony.walkers[0].supper {
                assert_eq!(*original_id.get_or_insert(m.id), m.id);
                assert_eq!(food.count, 1);
                match (m.site(), m.target()) {
                    (None, _) => open = true,
                    (Some(site), Some(_)) => {
                        assert!(open);
                        if !carrying {
                            let (roof, hidden) = colony.map.shelter(
                                site,
                                (site - start).unit(),
                                radius(SHRIMP[0].scale),
                                V(x, y, z),
                            );
                            assert!(roof > 0.5 && hidden > 0.5, "roof={roof}, hidden={hidden}");
                        }
                        carrying = true;
                    }
                    (Some(_), None) => {
                        assert!(carrying);
                        covered = true;
                    }
                }
            } else if covered {
                break;
            }
        }
        assert!(
            open && carrying && covered,
            "open={open}, carrying={carrying}, covered={covered}"
        );
        assert_eq!(food.count, 0);
        assert_eq!(food.eaten[3], 1);
    }

    #[test]
    fn planted_toes_stay_on_the_sand_through_turns_and_food_trips() {
        let mut walkers = Foragers::new(&crate::mesh::Mesh::default());
        let mut food = Food::default();
        food.scatter(0.);
        let mut out = [Pose::default(); COUNT];
        let mut swings = 0;
        let mut largest_link = 0f32;
        for tick in 1..=480 {
            let dt = 0.125;
            food.step(dt);
            walkers.step(tick as f32 * dt, dt, &mut food, std::iter::empty());
            for sub in 0..SUBSTEPS {
                let blend = (sub as f32 + 0.5) / SUBSTEPS as f32;
                let (rig, _) = walkers.sample(blend, &mut out);
                for (i, w) in walkers.walkers.iter().enumerate() {
                    let (a, b) = (w.samples[sub], w.samples[sub + 1]);
                    let mut planted = 0;
                    for leg in 0..LEGS {
                        let chain = rig[i].walking[leg].map(|[x, y, z, _]| V(x, y, z));
                        let toe = chain[3];
                        let clearance = toe.1 - sand_height(toe.0, toe.2);
                        assert!(clearance >= -0.0001);
                        if (a.toes[leg] - b.toes[leg]).len() < 1e-7
                            && clearance < 0.004 * SHRIMP[i].scale
                        {
                            planted += 1;
                            assert!((toe - a.toes[leg]).len() < 1e-7);
                        } else {
                            swings += 1;
                        }
                        for segment in chain[..3].windows(2) {
                            largest_link =
                                largest_link.max((segment[0] - segment[1]).len() / SHRIMP[i].scale);
                        }
                    }
                    if a.pose.attitude[3] == 0. && b.pose.attitude[3] == 0. {
                        assert!(planted >= 3);
                    }
                }
            }
        }
        assert!(swings > 500);
        assert!(largest_link < 0.19, "segment stretched to {largest_link}");
    }

    #[test]
    fn planted_feet_hold_their_triangle_on_the_way_up_and_down() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let mut colony = Foragers::new(&mesh);
        let mut food = Food::default();
        let mut poses = [Pose::default(); COUNT];
        let (mut pebbles, mut wood) = (0, 0);
        let (mut up, mut summit, mut down, mut back) = (false, false, false, false);
        for tick in 1..=8 * 41 {
            colony.step(tick as f32 / 8., 0.125, &mut food, std::iter::empty());
            let floor = colony.floor();
            for sub in 0..SUBSTEPS {
                let (rig, _) = colony.sample((sub as f32 + 0.5) / SUBSTEPS as f32, &mut poses);
                for (i, w) in colony.walkers.iter().enumerate() {
                    let [a, b] = [w.samples[sub], w.samples[sub + 1]];
                    if b.pose.attitude[3] > 0. || a.pose.attitude[3] > 0. {
                        continue;
                    }
                    let scale = SHRIMP[i].scale;
                    let mut planted = 0;
                    for (leg, chain) in rig[i].walking.iter().enumerate() {
                        let [hip, knee, ankle, toe] = chain.map(|[x, y, z, _]| V(x, y, z));
                        assert!(ankle.1 >= floor.height(ankle));
                        assert!((knee - hip).len() < 0.19 * scale);
                        let gap = toe.1 - floor.height(toe);
                        assert!(gap >= 0.);
                        if a.toes[leg] == b.toes[leg] {
                            assert_eq!(a.toes[leg], toe);
                            assert!((gap - 0.003 * scale).abs() < 1e-6);
                            planted += 1;
                            let height = toe.1 - sand_height(toe.0, toe.2);
                            if i == 0 && height > 0.08 {
                                wood += 1;
                            }
                            if i != 0 && height > 0.015 {
                                pebbles += 1;
                            }
                        }
                    }
                    assert!(planted >= 3, "tick {tick}, shrimp {i}");
                    if i == 0 && tick > 8 * 28 {
                        up |= b.pose.attitude[1] > 0.15;
                        summit |= up && b.rise > 0.095;
                        down |= summit && b.pose.attitude[1] < -0.20;
                        back |= down && b.rise < 0.01;
                    }
                }
            }
        }
        assert!(back && pebbles > 10 && wood > 10);
    }

    #[test]
    fn a_wafer_rests_on_the_root_within_reach_of_the_claws() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let mut colony = Foragers::new(&mesh);
        let mut food = Food::default();
        for tick in 1..=8 * 38 {
            if tick == 252 {
                let spot = colony.feeding_spot(0);
                assert!(colony.floor().height(spot) > sand_height(spot.0, spot.2) + 0.08);
                assert!(food.drop_wafer(spot));
            }
            food.step_on(0.125, |p| colony.floor().height(p));
            colony.step(tick as f32 / 8., 0.125, &mut food, std::iter::empty());
            if let Some(meal) = &colony.walkers[0].supper {
                assert!(meal.point.1 > colony.floor().height(meal.point));
                return;
            }
        }
        panic!("missed wafer on the root");
    }

    #[test]
    fn a_food_target_behind_the_shrimp_causes_a_braked_turn_and_tail_lag() {
        let patch = &SHRIMP[0];
        let dt = 1. / 32.;
        let map = RefugeMap::from_mesh(&crate::mesh::Mesh::default());
        let passage = Passage::new(&map, radius(patch.scale), &[], 0);
        let mut w = Walker::new(patch, &map.floor);
        let start = w.position;
        let ahead = start + V(0.98, 0., 0.);
        for t in 0..48 {
            w.advance(patch, Target::Grain(ahead), t as f32 * dt, dt, 1, &passage);
            w.samples[0] = w.samples[1];
        }
        let cruising = w.speed;
        let behind = w.position - V(0.92, 0., 0.20);
        let mut slowed = false;
        let mut restarted = false;
        let mut tail_turn = 0f32;
        for t in 48..140 {
            w.advance(patch, Target::Grain(behind), t as f32 * dt, dt, 1, &passage);
            w.samples[0] = w.samples[1];
            if w.turn.abs() > 1. {
                slowed |= w.speed < 0.15 * cruising;
            }
            if slowed && w.speed > 0.8 * cruising {
                restarted = true;
            }
            tail_turn = tail_turn.max(w.samples[1].pose.breathing[1].abs());
        }
        assert!(slowed && restarted && tail_turn > 0.12);
    }
}

#[cfg(test)]
mod swim_tests {
    use super::*;

    #[test]
    fn alternate_grazing_patches_clear_the_low_branches() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let map = RefugeMap::from_mesh(&mesh);
        for patch in SHRIMP {
            let offset = Walker::grazing_offset(patch, &map);
            assert!(offset.len() > 1.2 * patch.scale);
            for i in 0..128 {
                let p = Walker::waypoint(patch, i as f32 * PI / 64.) + offset;
                assert!(map.solid_clearance(p) >= 0.55 * patch.scale);
            }
        }
    }

    #[test]
    fn all_shrimp_leave_the_bed_row_and_land_before_resuming_their_walk() {
        let mut foragers = Foragers::new(&crate::mesh::Mesh::default());
        let mut food = Food::default();
        let mut completed = [0; COUNT];
        let mut since_launch = [None; COUNT];
        let mut staggered = [[false; 2]; COUNT];
        let mut peak = [0f32; COUNT];
        let mut poses = [Pose::default(); COUNT];
        for tick in 1..=8 * 125 {
            foragers.step(tick as f32 / 8., 0.125, &mut food, std::iter::empty());
            for sub in 0..SUBSTEPS {
                let (_, camera) = foragers.sample((sub as f32 + 1.) / SUBSTEPS as f32, &mut poses);
                for (i, w) in foragers.walkers.iter().enumerate() {
                    let a = w.samples[sub];
                    let b = w.samples[sub + 1];
                    let h = b.track.1;
                    let row = b.pose.attitude[3];
                    assert!((0.0..=1.).contains(&row));
                    let p = camera[i];
                    assert!(
                        (p.1 - bed(p.0, p.2) - 0.22 * SHRIMP[i].scale - h - b.rise).abs() < 0.0001
                    );
                    assert!((b.pose.center[1] - a.pose.center[1]).abs() < 0.055);
                    if row > 0. {
                        if since_launch[i].is_none() {
                            since_launch[i] = Some(a.track);
                        }
                        let planted = b.fold.iter().filter(|&&f| f == 0.).count();
                        if (1..LEGS).contains(&planted) {
                            let landing = h < a.track.1;
                            staggered[i][landing as usize] = true;
                            for (toe, &fold) in b.toes.iter().zip(&b.fold) {
                                if fold == 0. {
                                    let gap = toe.1 - foragers.floor().height(*toe);
                                    assert!((gap - 0.003 * SHRIMP[i].scale).abs() < 1e-6);
                                }
                            }
                        }
                        peak[i] = peak[i].max(h);
                        if h > 0.3 {
                            assert!(row > 0.65);
                        }
                        if h > 0.18 {
                            assert!(b.toes.iter().all(|p| p.1 > sand_height(p.0, p.2) + 0.12));
                        }
                    } else if let Some(start) = since_launch[i].take() {
                        assert!((b.track - start).len() > 1.15 * SHRIMP[i].scale);
                        assert!(peak[i] > 0.36);
                        assert!(
                            b.toes
                                .iter()
                                .all(|p| (p.1 - sand_height(p.0, p.2)).abs() < 0.003)
                        );
                        completed[i] += 1;
                        assert_eq!(staggered[i], [true, true], "shrimp {i}");
                        staggered[i] = [false; 2];
                        peak[i] = 0.;
                    } else {
                        assert!(h.abs() < 0.0001);
                    }
                }
            }
        }
        assert!(completed.iter().all(|&n| n >= 2), "{completed:?}");
    }
}
