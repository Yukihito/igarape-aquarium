//! Foot contacts live in tank coordinates. The rendered hip is solved against
//! the same contact after interpolating the body, even between simulation ticks.
use super::{
    COUNT, SHRIMP, ShrimpProfile,
    refuge::{RefugeMap, radius},
    retreat::{Passage, Reservation, Supper},
};
use crate::{
    food::{Eater, Food, Grain},
    habitat::{bed, sand_height},
    math::{V, shortest},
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

fn world_point(p: V, pose: &Pose) -> V {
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

fn ground_foot(i: usize, centre: V, yaw: f32, scale: f32) -> V {
    let h = hip(i);
    let (s, c) = yaw.sin_cos();
    let x = h.0 - 0.015 - 0.061 * (i % 3) as f32;
    let z = h.2.signum() * 0.228;
    let xw = centre.0 + scale * (x * c - z * s);
    let zw = centre.2 + scale * (x * s + z * c);
    V(xw, sand_height(xw, zw) + 0.003 * scale, zw)
}

fn world_vector(p: V, pose: &Pose) -> V {
    let (r, k) = pose.breathing[0].sin_cos();
    let (s, c) = pose.attitude[1].sin_cos();
    let (y, h) = pose.attitude[0].sin_cos();
    let up = p.1 * k - p.2 * r;
    let side = p.1 * r + p.2 * k;
    let x = p.0 * c - up * s;
    V(x * h - side * y, p.0 * s + up * c, x * y + side * h)
}

fn joints(pose: &Pose, leg: usize, toe: V) -> [[f32; 4]; JOINTS] {
    let [x, y, z, scale] = pose.center;
    let hip = V(x, y, z) + world_vector(hip(leg), pose) * scale;
    let ankle =
        toe + world_vector(V(-0.030, 0.025, if leg < 3 { 0.012 } else { -0.012 }), pose) * scale;
    let chord = ankle - hip;
    let d = chord.len().max(0.00001);
    let axis = chord / d;
    let pole = world_vector(
        V(
            -0.80,
            0.36 - 1.12 * pose.attitude[3],
            if leg < 3 { -0.55 } else { 0.55 },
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
    pose: Pose,
    toes: [V; LEGS],
    feeding: FeedingPose,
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
    samples: [Sample; SUBSTEPS + 1],
}

impl Walker {
    fn new(patch: &ShrimpProfile) -> Self {
        let angle = patch.phase;
        let position = Self::waypoint(patch, angle);
        let yaw = (-0.28 * angle.sin()).atan2(0.54 * angle.cos());
        let toes = std::array::from_fn(|i| ground_foot(i, position, yaw, patch.scale));
        let sample = Sample {
            feeding: FeedingPose::default(),
            track: position,
            toes,
            pose: Pose {
                center: [
                    position.0,
                    bed(position.0, position.2) + 0.008,
                    position.2,
                    patch.scale,
                ],
                attitude: [yaw, 0., angle, 0.],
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

    fn handle_food(&mut self, sub: usize, h: f32, meal: Option<(usize, Grain)>, food: &mut Food) {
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
                resting.1 = sand_height(resting.0, resting.2) + 0.6 * m.start_radius;
                m.point = m.point.lerp(resting, 1. - (-7. * h).exp());
            }
            let radius = m.radius();
            if m.target().is_none() && grip < 0.01 {
                m.point.1 = sand_height(m.point.0, m.point.2) + radius * 0.60;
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
        V(
            patch.x + 0.54 * angle.sin(),
            0.,
            patch.z + 0.28 * angle.cos(),
        )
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

    fn swim_step(&mut self, mut trip: Swim, patch: &ShrimpProfile, time: f32, dt: f32, sub: usize) {
        trip.elapsed = (trip.elapsed + dt).min(trip.duration);
        let t = trip.elapsed / trip.duration;
        let scale = patch.scale;
        let delta = trip.end - trip.start.track;
        let p = trip.start.track + delta * smooth(t);
        let lift = (PI * t).sin().powi(2) * trip.height;
        let power = smooth(t / 0.18) * smooth((1. - t) / 0.24);
        let yaw = trip.start.pose.attitude[0]
            + shortest(delta.2.atan2(delta.0) - trip.start.pose.attitude[0]) * smooth(t / 0.25);
        let forward = V(yaw.cos(), 0., yaw.sin());
        let along = forward * (0.26 * scale);
        let slope = ((bed(p.0 + along.0, p.2 + along.2) - bed(p.0 - along.0, p.2 - along.2))
            / (2. * along.len()))
        .atan();
        let carry = 1. - smooth(t / 0.20);
        let altitude = bed(p.0, p.2) + scale * 0.012 + lift;
        let pose = Pose {
            center: [
                p.0,
                altitude
                    + carry
                        * (trip.start.pose.center[1]
                            - bed(trip.start.track.0, trip.start.track.2)
                            - scale * 0.012),
                p.2,
                scale,
            ],
            attitude: [
                yaw,
                slope + carry * (trip.start.pose.attitude[1] - slope) + 0.27 * (2. * PI * t).sin(),
                time * 6.3 + patch.phase * 3.1,
                power,
            ],
            breathing: [
                carry * trip.start.pose.breathing[0],
                carry * trip.start.pose.breathing[1],
                carry * trip.start.pose.breathing[2] + (1. - carry) * (0.035 + power * 0.07),
                carry * trip.start.pose.breathing[3] + 0.12 * power,
            ],
            ..Pose::default()
        };
        let centre = V(p.0, pose.center[1], p.2);
        let toes = std::array::from_fn(|i| {
            let mut extended = ground_foot(i, p, yaw, scale);
            extended.1 += lift;
            // Preserve the stance at release and extend the legs again on descent.
            let release = trip.start.toes[i]
                - ground_foot(i, trip.start.track, trip.start.pose.attitude[0], scale);
            extended = extended + release * carry;
            let h = hip(i);
            let tucked =
                centre + world_vector(V(h.0 - 0.15, 0.091, h.2.signum() * 0.105), &pose) * scale;
            extended.lerp(tucked, power)
        });
        self.position = p;
        self.yaw = yaw;
        self.samples[sub] = Sample {
            feeding: FeedingPose::default(),
            track: V(p.0, lift, p.2),
            pose,
            toes,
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
            self.swim_step(trip, patch, time, dt, sub);
            return;
        }
        let scale = patch.scale;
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
                    duration: 1.20 + distance / (1.20 * scale),
                    height: (distance * 0.43).clamp(0.38, 0.94),
                };
                self.swim_step(trip, patch, time, dt, sub);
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
        let (s, c) = self.yaw.sin_cos();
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
                let neutral = ground_foot(i, self.position, self.yaw, scale);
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
                        i,
                        self.position + forward * (self.speed * lead),
                        self.yaw + self.turn * lead,
                        scale,
                    );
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
                    sand_height(p.0, p.2) + scale * (0.003 + 0.060 * lift * lift),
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
        let slope_at = |dir: V| {
            let step = dir * (0.26 * scale);
            ((bed(p.0 + step.0, p.2 + step.2) - bed(p.0 - step.0, p.2 - step.2))
                / (2. * step.len()))
            .atan()
        };
        let previous = self.samples[sub - 1].pose;
        let roll = -slope_at(V(-s, 0., c)) + 0.055 * shifted + 0.025 * self.turn;
        let pitch =
            slope_at(forward) + 0.020 * arc * arc - 0.050 * (self.speed - old_speed) / (dt * scale);
        let brake = ((old_speed - self.speed) / (dt * scale)).clamp(0., 1.);
        // A short adjustment at rest and a trailing bend on turns; the
        // abdomen and tail fan relax over a longer interval than the legs.
        let tuck = (0.5 + 0.5 * (time * 1.57 + patch.phase * 2.).sin()).powi(12);
        let tail_lift = 0.035 + 0.09 * activity + 0.17 * brake + 0.20 * tuck;
        let response = 1. - (-6. * dt).exp();
        let ease = |a: f32, b: f32| a + (b - a) * response;
        self.samples[sub] = Sample {
            feeding: FeedingPose::default(),
            track: self.position,
            toes,
            pose: Pose {
                center: [
                    p.0,
                    bed(p.0, p.2) + scale * (0.012 + 0.014 * arc * arc),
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
        Self {
            walkers: std::array::from_fn(|i| Walker::new(&SHRIMP[i])),
            map: RefugeMap::from_mesh(mesh),
        }
    }
    pub fn reset(&mut self) {
        self.walkers = std::array::from_fn(|i| Walker::new(&SHRIMP[i]));
    }
    pub fn meals(&self) -> [Option<usize>; COUNT] {
        self.walkers
            .each_ref()
            .map(|w| w.supper.as_ref().map(|m| m.id))
    }
    pub fn feeding_spot(&self, index: usize) -> V {
        let w = &self.walkers[index];
        let p = w.swim.map_or(w.position, |trip| trip.end)
            + V(w.yaw.cos(), 0., w.yaw.sin()) * (0.32 * SHRIMP[index].scale);
        V(p.0, bed(p.0, p.2) + 0.20, p.2)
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
                w.handle_food(sub, h, meal, food);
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
            tracks[index] = V(p.0, bed(p.0, p.2) + p.1 + 0.22 * SHRIMP[index].scale, p.2);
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
            rig[index].feeding = [
                [local.0, local.1, local.2, mix(a_feed.weight, b_feed.weight)],
                [
                    mix(a_feed.grip, b_feed.grip),
                    mix(a_feed.radius, b_feed.radius) / pose.center[3],
                    0.,
                    0.,
                ],
            ];
            for leg in 0..LEGS {
                let toe = a.toes[leg] + (b.toes[leg] - a.toes[leg]) * u;
                rig[index].walking[leg] = joints(pose, leg, toe);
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
        tank.feed();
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
            let w = Walker::new(&patch);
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
            food.step(0.125);
            colony.step(tick as f32 / 8., 0.125, &mut food, std::iter::empty());
            if let Some(m) = &colony.walkers[0].supper {
                assert_eq!(*original_id.get_or_insert(m.id), m.id);
                assert_eq!(food.count, 1);
                match (m.site(), m.target()) {
                    (None, _) => open = true,
                    (Some(_), Some(_)) => {
                        assert!(open);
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
        food.scatter();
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
    fn a_food_target_behind_the_shrimp_causes_a_braked_turn_and_tail_lag() {
        let patch = &SHRIMP[0];
        let mut w = Walker::new(patch);
        let dt = 1. / 32.;
        let map = RefugeMap::from_mesh(&crate::mesh::Mesh::default());
        let passage = Passage::new(&map, radius(patch.scale), &[], 0);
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
                    assert!((p.1 - bed(p.0, p.2) - 0.22 * SHRIMP[i].scale - h).abs() < 0.0001);
                    assert!((b.pose.center[1] - a.pose.center[1]).abs() < 0.055);
                    if row > 0. {
                        if since_launch[i].is_none() {
                            since_launch[i] = Some(a.track);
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
