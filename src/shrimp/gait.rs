//! Foot contacts live in tank coordinates. The rendered hip is solved against
//! the same contact after interpolating the body, even between simulation ticks.
use super::{COUNT, PATCHES, Patch};
use crate::{
    food::{Eater, Food},
    habitat::{bed, sand_height},
    math::{V, shortest},
    mesh::Pose,
};
use std::f32::consts::PI;

pub(super) const LEGS: usize = 6;
pub(super) const JOINTS: usize = 4;
const SUBSTEPS: usize = 4;
pub type LegRig = [[[f32; 4]; JOINTS]; COUNT * LEGS];

fn approach(current: f32, target: f32, limit: f32) -> f32 {
    current + (target - current).clamp(-limit, limit)
}

fn hip(i: usize) -> V {
    let side = if i < 3 { -1. } else { 1. };
    V(0.095 - 0.073 * (i % 3) as f32, 0.178, side * 0.062)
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
    handling: f32,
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
            handling: 0.,
            meal: None,
            group: 0,
            swing: 1.,
            duration: 0.16,
            from: toes,
            land: toes,
            samples: [sample; SUBSTEPS + 1],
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

    fn advance(&mut self, patch: &Patch, meal: Option<V>, time: f32, dt: f32, sub: usize) {
        if let Some(trip) = self.swim {
            self.swim_step(trip, patch, time, dt, sub);
            return;
        }
        let scale = patch.scale;
        self.relocation_in -= dt;
        if self.relocation_in <= 0. && meal.is_none() && self.handling <= 0. {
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
        let delta = target - self.position;
        let reach = if meal.is_some() {
            0.29 * scale
        } else {
            0.045 * scale
        };
        let arrived = delta.len() < reach + 0.015;
        if arrived && meal.is_none() && self.rest <= 0. {
            self.rest = 1.2 + 1.4 * (0.5 + 0.5 * (self.route * 2.17).sin());
            self.route += 1.2 + 0.25 * self.route.cos();
        }
        self.rest = (self.rest - dt).max(0.);
        self.handling = (self.handling - dt).max(0.);
        let wait = self.handling > 0. || (self.rest > 0. && meal.is_none());
        let angle = shortest(delta.2.atan2(delta.0) - self.yaw);
        if !wait && delta.len() > 1.85 * scale && angle.abs() < 0.50 && self.swing >= 1. {
            let end = target - delta.unit() * reach;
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
        let turn_target = if wait || delta.len() < 0.012 {
            0.
        } else {
            (angle * 4.3).clamp(-2.05, 2.05)
        };
        self.turn = approach(self.turn, turn_target, dt * 6.0);
        self.yaw = shortest(self.yaw + self.turn * dt);
        let cruise = (if meal.is_some() { 0.44 } else { 0.32 }) * scale;
        let target_speed = if wait {
            0.
        } else {
            cruise.min(((delta.len() - reach) * 2.).max(0.)) * angle.cos().max(0.).powi(2)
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
        self.position = self.position + forward * (self.speed * dt);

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

pub struct Foragers {
    walkers: [Walker; COUNT],
}
impl Default for Foragers {
    fn default() -> Self {
        Self {
            walkers: std::array::from_fn(|i| Walker::new(&PATCHES[i])),
        }
    }
}
impl Foragers {
    pub fn step(&mut self, time: f32, dt: f32, food: &mut Food) {
        for (w, patch) in self.walkers.iter_mut().zip(&PATCHES) {
            let p = w.position;
            let meal = if w.handling <= 0. {
                food.target(
                    Eater::Shrimp,
                    V(p.0, bed(p.0, p.2), p.2),
                    4.8,
                    w.meal,
                    |g| {
                        g.settled
                            && w.swim.is_none_or(|trip| {
                                let location = V(g.p.0, 0., g.p.2);
                                (location - trip.end).len() < 0.40
                            })
                    },
                )
            } else {
                None
            };
            w.meal = meal.map(|(id, _)| id);
            w.samples[0] = w.samples[SUBSTEPS];
            for sub in 1..=SUBSTEPS {
                let h = dt / SUBSTEPS as f32;
                w.advance(
                    patch,
                    meal.map(|(_, g)| g.p),
                    time - (SUBSTEPS - sub) as f32 * h,
                    h,
                    sub,
                );
            }
            if w.swim.is_none()
                && let Some((id, _)) = meal
            {
                let claws = w.position + V(w.yaw.cos(), 0., w.yaw.sin()) * (0.30 * patch.scale);
                if food.bite(
                    id,
                    V(claws.0, bed(claws.0, claws.2) + 0.02, claws.2),
                    0.085,
                    Eater::Shrimp,
                ) {
                    w.handling = 2.4;
                    w.meal = None;
                }
            }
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
            for leg in 0..LEGS {
                let toe = a.toes[leg] + (b.toes[leg] - a.toes[leg]) * u;
                rig[index * LEGS + leg] = joints(pose, leg, toe);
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
    fn planted_toes_stay_on_the_sand_through_turns_and_food_trips() {
        let mut walkers = Foragers::default();
        let mut food = Food::default();
        food.scatter();
        let mut out = [Pose::default(); COUNT];
        let mut swings = 0;
        let mut largest_link = 0f32;
        for tick in 1..=480 {
            let dt = 0.125;
            food.step(dt);
            walkers.step(tick as f32 * dt, dt, &mut food);
            for sub in 0..SUBSTEPS {
                let blend = (sub as f32 + 0.5) / SUBSTEPS as f32;
                let (rig, _) = walkers.sample(blend, &mut out);
                for (i, w) in walkers.walkers.iter().enumerate() {
                    let (a, b) = (w.samples[sub], w.samples[sub + 1]);
                    let mut planted = 0;
                    for leg in 0..LEGS {
                        let chain = rig[LEGS * i + leg].map(|[x, y, z, _]| V(x, y, z));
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
        let start = w.position;
        let ahead = start + V(0.98, 0., 0.);
        for t in 0..48 {
            w.advance(patch, Some(ahead), t as f32 * dt, dt, 1);
            w.samples[0] = w.samples[1];
        }
        let cruising = w.speed;
        let behind = w.position - V(0.92, 0., 0.20);
        let mut slowed = false;
        let mut restarted = false;
        let mut tail_turn = 0f32;
        for t in 48..140 {
            w.advance(patch, Some(behind), t as f32 * dt, dt, 1);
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
        let mut foragers = Foragers::default();
        let mut food = Food::default();
        let mut completed = [0; COUNT];
        let mut since_launch = [None; COUNT];
        let mut peak = [0f32; COUNT];
        let mut poses = [Pose::default(); COUNT];
        for tick in 1..=8 * 125 {
            foragers.step(tick as f32 / 8., 0.125, &mut food);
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
