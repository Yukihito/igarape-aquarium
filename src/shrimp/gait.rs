//! Foot contacts live in tank coordinates. The rendered hip is solved against
//! the same contact after interpolating the body, even between simulation ticks.
use super::{
    COUNT, PATCHES, Patch,
    refuge::{Keepout, RefugeMap, radius},
};
use crate::{
    food::{Eater, Food, Grain},
    habitat::{bed, sand_height},
    math::{V, shortest},
    mesh::Pose,
};
use std::f32::consts::PI;

pub(super) const LEGS: usize = 6;
pub(super) const JOINTS: usize = 4;
const SUBSTEPS: usize = 4;
#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct LegRig {
    walking: [[[f32; 4]; JOINTS]; COUNT * LEGS],
    // Food position in shell coordinates, meal blend, grip and remaining radius.
    feeding: [[[f32; 4]; 2]; COUNT],
}

#[derive(Clone, Copy, Default)]
struct FeedingPose {
    grain: V,
    weight: f32,
    grip: f32,
    radius: f32,
}

#[derive(Clone, Copy)]
enum Dining {
    Open,
    CarryTo(V),
    Covered(V),
}
struct Supper {
    id: usize,
    start_radius: f32,
    eaten: f32,
    duration: f32,
    site: Dining,
    path: Vec<V>,
    progress_from: V,
    stalled: f32,
    reconsider_after: f32,
    point: V,
}

fn incoming(food: V, position: V, velocity: V) -> bool {
    let gap = food - position;
    let t = (gap.dot(velocity) / velocity.dot(velocity).max(0.0001)).clamp(0., 1.35);
    gap.len() < 0.42 || (t > 0.12 && (gap - velocity * t).len() < 0.72 && gap.len() < 1.55)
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
    fn new(patch: &Patch) -> Self {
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
    fn occupied_space(&self, scale: f32) -> Vec<Keepout> {
        let room = radius(scale);
        let mut last = self.position;
        let mut occupied = vec![Keepout {
            a: last,
            b: self.swim.map_or(last, |s| s.end),
            radius: room,
        }];
        if let Some(meal) = &self.supper {
            for &waypoint in meal.path.iter().rev() {
                occupied.push(Keepout {
                    a: last,
                    b: waypoint,
                    radius: room + 0.04,
                });
                last = waypoint;
            }
            if let Dining::Covered(site) | Dining::CarryTo(site) = meal.site {
                occupied.push(Keepout {
                    a: site,
                    b: site,
                    radius: room + 0.12,
                });
            }
        }
        occupied
    }

    fn find_cover(
        &mut self,
        mut neighbours: impl Iterator<Item = (V, V)>,
        map: &RefugeMap,
        room: f32,
        occupied: &[Keepout],
    ) {
        if let Some(m) = &mut self.supper
            && matches!(m.site, Dining::Open)
            && m.eaten > m.reconsider_after
            && let Some((rival, _)) = neighbours.find(|&(p, v)| incoming(m.point, p, v))
            && let Some(path) = map.retreat(self.position, rival, room, occupied)
        {
            m.site = Dining::CarryTo(path[0]);
            m.path = path;
            m.progress_from = self.position;
            m.stalled = 0.;
        }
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
            self.supper = Some(Supper {
                id,
                point: g.p,
                start_radius: radius,
                eaten: 0.,
                duration: 7.0 + radius * 100.,
                site: Dining::Open,
                path: Vec::new(),
                progress_from: self.position,
                stalled: 0.,
                reconsider_after: 0.9,
            });
        }
        if let Some(m) = &mut self.supper {
            let before = self.samples[sub - 1].feeding;
            let mut grip = before.grip;
            if let Dining::CarryTo(site) = m.site {
                if self.swim.is_none()
                    && m.path.len() > 1
                    && (self.position - *m.path.last().unwrap()).len() < 0.075
                {
                    m.path.pop();
                }
                if (self.position - m.progress_from).len() > 0.045 {
                    m.progress_from = self.position;
                    m.stalled = 0.;
                } else {
                    m.stalled += h;
                }
                grip = approach(grip, 1., 3.5 * h);
                let clasp = world_point(V(0.317, 0.096, 0.), &pose);
                m.point = m.point.lerp(clasp, if grip >= 1. { 1. } else { 0.32 });
                if self.swim.is_none() && m.path.len() == 1 && (site - self.position).len() < 0.065
                {
                    m.path.clear();
                    m.site = Dining::Covered(site);
                } else if self.swim.is_none() && m.stalled > 3.5 {
                    // A newcomer may close off a bend. Put the same grain down,
                    // release the old route, and look again after a few bites.
                    m.site = Dining::Open;
                    m.path.clear();
                    m.reconsider_after = m.eaten + 1.;
                }
            } else {
                m.eaten += h;
                if matches!(m.site, Dining::Covered(_)) || grip > 0. {
                    grip = approach(grip, 0., 2. * h);
                    let mut resting = world_point(V(0.32, 0., 0.), &pose);
                    resting.1 = sand_height(resting.0, resting.2) + 0.6 * m.start_radius;
                    m.point = m.point.lerp(resting, 1. - (-7. * h).exp());
                }
            }
            let left = (1. - m.eaten / m.duration).clamp(0., 1.);
            let radius = m.start_radius * left.powf(0.52);
            if !matches!(m.site, Dining::CarryTo(_)) && grip < 0.01 {
                m.point.1 = sand_height(m.point.0, m.point.2) + radius * 0.60;
            }
            food.handle(m.id, m.point, radius, !matches!(m.site, Dining::Open));
            self.samples[sub].feeding = FeedingPose {
                grain: m.point,
                radius,
                grip,
                weight: smooth(m.eaten / 0.32) * smooth((m.duration - m.eaten) / 0.32),
            };
            if left <= 0. {
                food.finish_meal(m.id);
                self.supper = None;
                self.meal = None;
            }
        }
    }
    fn waypoint(patch: &Patch, angle: f32) -> V {
        V(
            patch.x + 0.54 * angle.sin(),
            0.,
            patch.z + 0.28 * angle.cos(),
        )
    }

    fn swim_step(&mut self, mut trip: Swim, patch: &Patch, time: f32, dt: f32, sub: usize) {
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
        patch: &Patch,
        meal: Option<V>,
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
        self.relocation_in -= dt;
        if self.relocation_in <= 0. && meal.is_none() && self.supper.is_none() {
            self.patch_offset = if self.patch_offset.len() > 0.1 {
                V::default()
            } else {
                V(
                    if patch.x > 1.0 { -1.52 } else { 1.52 },
                    0.,
                    1.35 + 0.18 * patch.phase.cos(),
                )
            };
            self.relocation_in = 30. + 3. * patch.phase;
        }
        let target = meal
            .map(|p| V(p.0, 0., p.2))
            .unwrap_or_else(|| Self::waypoint(patch, self.route) + self.patch_offset);
        let mut delta = target - self.position;
        let carrying = self
            .supper
            .as_ref()
            .is_some_and(|m| matches!(m.site, Dining::CarryTo(_)));
        let reach = if carrying {
            0.05 * scale
        } else if meal.is_some() {
            0.29 * scale
        } else {
            0.045 * scale
        };
        let arrived = delta.len() < reach + 0.015;
        if arrived && self.supper.is_none() && meal.is_none() && self.rest <= 0. {
            self.rest = 1.2 + 1.4 * (0.5 + 0.5 * (self.route * 2.17).sin());
            self.route += 1.2 + 0.25 * self.route.cos();
        }
        self.rest = (self.rest - dt).max(0.);
        let wait = (self.supper.is_some() && !carrying) || (self.rest > 0. && meal.is_none());
        // Let a passing carrier or an animal already eating in cover have room.
        // Turn before stepping into its space instead of pushing planted feet apart.
        let room = radius(scale);
        let ahead = self.position + delta.unit() * delta.len().min(0.7);
        let mut yield_speed = 1.;
        if !carrying && !wait {
            for obstacle in passage.guarded {
                if obstacle.blocks(self.position, ahead, room + 0.08) {
                    let away = (self.position - obstacle.nearest(self.position)).unit();
                    let mut side = V(-away.2, 0., away.0);
                    if side.dot(delta) < 0. {
                        side = -side;
                    }
                    delta = (side + away * 0.8).unit() * delta.len().min(0.85);
                    yield_speed = 0.65;
                    break;
                }
            }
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
            let distance = (end - self.position).len();
            if (!carrying || passage.map.can_swim(self.position, end, room))
                && !passage
                    .guarded
                    .iter()
                    .any(|o| o.blocks(self.position, end, room + 0.04))
            {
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
        if (!carrying || passage.map.walk_step(self.position, next, room))
            && !passage
                .guarded
                .iter()
                .any(|o| o.blocks(self.position, next, room))
        {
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
            },
        };
    }
}

struct Passage<'a> {
    map: &'a RefugeMap,
    guarded: &'a [Keepout],
}
pub struct Foragers {
    walkers: [Walker; COUNT],
    map: RefugeMap,
}
impl Foragers {
    pub fn new(mesh: &crate::mesh::Mesh) -> Self {
        Self {
            walkers: std::array::from_fn(|i| Walker::new(&PATCHES[i])),
            map: RefugeMap::from_mesh(mesh),
        }
    }
    pub fn reset(&mut self) {
        self.walkers = std::array::from_fn(|i| Walker::new(&PATCHES[i]));
    }
    pub fn meals(&self) -> [Option<usize>; COUNT] {
        self.walkers
            .each_ref()
            .map(|w| w.supper.as_ref().map(|m| m.id))
    }
    pub fn feeding_spot(&self) -> V {
        let w = &self.walkers[0];
        let p = w.swim.map_or(w.position, |trip| trip.end)
            + V(w.yaw.cos(), 0., w.yaw.sin()) * (0.32 * PATCHES[0].scale);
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
        let dining = self.walkers.iter().any(|w| w.supper.is_some());
        let mut occupied: [_; COUNT] = std::array::from_fn(|i| {
            if dining {
                self.walkers[i].occupied_space(PATCHES[i].scale)
            } else {
                Vec::new()
            }
        });
        let mut guarding = self.walkers.each_ref().map(|w| {
            w.supper
                .as_ref()
                .is_some_and(|m| !matches!(m.site, Dining::Open))
        });
        for (i, (w, patch)) in self.walkers.iter_mut().zip(&PATCHES).enumerate() {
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
            let mut other_space = Vec::new();
            let mut guarded = Vec::new();
            for (j, space) in occupied.iter().enumerate() {
                if j != i {
                    other_space.extend_from_slice(space);
                    if guarding[j] {
                        guarded.extend_from_slice(space);
                    }
                }
            }
            w.find_cover(
                rivals.chain(fish.clone()),
                &self.map,
                radius(patch.scale),
                &other_space,
            );
            let passage = Passage {
                map: &self.map,
                guarded: &guarded,
            };
            let h = dt / SUBSTEPS as f32;
            for sub in 1..=SUBSTEPS {
                let destination = w
                    .supper
                    .as_ref()
                    .and_then(|m| m.path.last().copied())
                    .or_else(|| meal.map(|(_, g)| g.p));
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
            if dining {
                occupied[i] = w.occupied_space(patch.scale);
            }
            guarding[i] = w
                .supper
                .as_ref()
                .is_some_and(|m| !matches!(m.site, Dining::Open));
        }
    }

    pub fn sample(&self, blend: f32, out: &mut [Pose]) -> (LegRig, V) {
        let mut rig = LegRig::default();
        let at = blend * SUBSTEPS as f32;
        let i = (at as usize).min(SUBSTEPS - 1);
        let u = at - i as f32;
        for (index, (w, pose)) in self.walkers.iter().zip(out).enumerate() {
            let (a, b) = (w.samples[i], w.samples[i + 1]);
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
            rig.feeding[index] = [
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
                rig.walking[index * LEGS + leg] = joints(pose, leg, toe);
            }
        }
        // Follow the route along the sand; rocking the camera with the shell
        // would make planted feet and stones appear to shift together.
        let tracked = &self.walkers[0].samples;
        let p = tracked[i].track.lerp(tracked[i + 1].track, u);
        (
            rig,
            V(p.0, bed(p.0, p.2) + p.1 + 0.22 * PATCHES[0].scale, p.2),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for (i, start) in starts.into_iter().enumerate() {
            let patch = Patch {
                x: start.0,
                z: start.2 - 0.28,
                scale: PATCHES[i].scale,
                phase: 0.,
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
                    && let Dining::CarryTo(site) | Dining::Covered(site) = m.site
                {
                    let room = radius(PATCHES[i].scale);
                    for &(j, other) in &sites {
                        let gap: V = site - other;
                        assert!(gap.len() >= room + radius(PATCHES[j].scale));
                        for sub in 1..=SUBSTEPS {
                            let here = w.samples[sub].track;
                            let there = colony.walkers[j].samples[sub].track;
                            assert!((here - there).len() >= room + radius(PATCHES[j].scale) - 0.03);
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
                    settled[i] |= matches!(m.site, Dining::Covered(_));
                }
            }
            simultaneous = simultaneous.max(sites.len());
        }
        assert_eq!(simultaneous, COUNT);
        assert_eq!(settled, [true; COUNT]);
        assert_eq!(food.eaten[3], COUNT);
    }

    #[test]
    fn a_rival_prompts_a_retreat_with_the_same_wafer_then_feeding_resumes() {
        let mut mesh = crate::mesh::Mesh::default();
        crate::habitat::build(&mut mesh);
        let mut colony = Foragers::new(&mesh);
        let mut food = Food::default();
        assert!(food.drop_wafer(colony.feeding_spot()));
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
                match m.site {
                    Dining::Open => open = true,
                    Dining::CarryTo(_) => {
                        assert!(open);
                        carrying = true;
                    }
                    Dining::Covered(_) => {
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
        let here = V::default();
        assert!(incoming(here, V(1., 0., 0.), V(-0.6, 0., 0.)));
        assert!(!incoming(here, V(1., 0., 0.), V(0.6, 0., 0.)));
        assert!(!incoming(here, V(0., 2., 0.), V(0.5, 0., 0.)));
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
                        let chain = rig.walking[LEGS * i + leg].map(|[x, y, z, _]| V(x, y, z));
                        let toe = chain[3];
                        let clearance = toe.1 - sand_height(toe.0, toe.2);
                        assert!(clearance >= -0.0001);
                        if (a.toes[leg] - b.toes[leg]).len() < 1e-7
                            && clearance < 0.004 * PATCHES[i].scale
                        {
                            planted += 1;
                            assert!((toe - a.toes[leg]).len() < 1e-7);
                        } else {
                            swings += 1;
                        }
                        for segment in chain[..3].windows(2) {
                            largest_link = largest_link
                                .max((segment[0] - segment[1]).len() / PATCHES[i].scale);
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
        let patch = &PATCHES[0];
        let mut w = Walker::new(patch);
        let dt = 1. / 32.;
        let map = RefugeMap::from_mesh(&crate::mesh::Mesh::default());
        let passage = Passage {
            map: &map,
            guarded: &[],
        };
        let start = w.position;
        let ahead = start + V(0.98, 0., 0.);
        for t in 0..48 {
            w.advance(patch, Some(ahead), t as f32 * dt, dt, 1, &passage);
            w.samples[0] = w.samples[1];
        }
        let cruising = w.speed;
        let behind = w.position - V(0.92, 0., 0.20);
        let mut slowed = false;
        let mut restarted = false;
        let mut tail_turn = 0f32;
        for t in 48..140 {
            w.advance(patch, Some(behind), t as f32 * dt, dt, 1, &passage);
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
    fn all_four_leave_the_bed_row_and_land_before_resuming_their_walk() {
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
                    if i == 0 {
                        assert!(
                            (camera.1 - bed(camera.0, camera.2) - 0.22 * PATCHES[i].scale - h)
                                .abs()
                                < 0.0001
                        );
                    }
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
                        assert!((b.track - start).len() > 1.15 * PATCHES[i].scale);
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
