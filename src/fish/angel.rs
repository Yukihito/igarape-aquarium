//! Angelfish alternate open-water glides with visits to particular branches and plants.
use super::behaviour::Tetras;
use super::{
    Fish, Pose,
    behaviour::{Body, DT, closing_excess},
};
use crate::food::{Eater, Food};
use crate::{
    habitat,
    math::{Rng, V, shortest},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Cruise,
    Approach(usize),
    Linger(usize),
}

#[derive(Clone, Copy)]
struct Temperament {
    pace: f32,
    cruise_seconds: f32,
    wood_preference: f32,
    linger_seconds: f32,
}

const INDIVIDUALS: [Temperament; 3] = [
    // The first often interrupts a glide to inspect leaves.
    Temperament {
        pace: 0.32,
        cruise_seconds: 6.,
        wood_preference: 0.19,
        linger_seconds: 4.6,
    },
    // The second settles by wood and waits longer before venturing out again.
    Temperament {
        pace: 0.24,
        cruise_seconds: 7.,
        wood_preference: 0.92,
        linger_seconds: 12.5,
    },
    // The third spends more time crossing the channel between short visits.
    Temperament {
        pace: 0.40,
        cruise_seconds: 16.,
        wood_preference: 0.48,
        linger_seconds: 2.8,
    },
];

struct Angel {
    meal: Option<usize>,
    chew: f32,
    chase: f32,
    chase_cooldown: f32,
    intruder: V,
    body: Body,
    traits: Temperament,
    activity: Activity,
    goal: V,
    time_left: f32,
    last_site: Option<usize>,
    rng: Rng,
}

impl Angel {
    fn cruise(&mut self) {
        self.activity = Activity::Cruise;
        // Swim out from the bank; a new point can be noticed along the way.
        let across = if self.body.p.0 < 0. { 1. } else { -1. };
        self.goal = V(
            across * self.rng.range(1.5, 3.55),
            self.rng.range(1.55, 3.15),
            self.rng.range(1.35, 2.55),
        );
        self.time_left = self.traits.cruise_seconds * self.rng.range(0.65, 1.4);
    }

    fn inspect(&mut self, sites: &[V; 4], claimed: &[bool; 4], scale: f32) {
        // Nearby and unoccupied features catch attention more often.
        let mut weights = [0.; 4];
        for (i, weight) in weights.iter_mut().enumerate() {
            let preference = if i < 2 {
                self.traits.wood_preference
            } else {
                1. - self.traits.wood_preference
            };
            *weight = preference / (0.75 + (sites[i] - self.body.p).len())
                * if claimed[i] { 0.04 } else { 1. }
                * if self.last_site == Some(i) { 0.42 } else { 1. };
        }
        let mut draw = self.rng.f() * weights.iter().sum::<f32>();
        let site = weights
            .iter()
            .position(|w| {
                draw -= w;
                draw <= 0.
            })
            .unwrap_or(3);
        let feature = sites[site];
        // Stop on the open-channel side. Leave room for the high fins and trailing filaments.
        self.goal = V(
            feature.0 - feature.0.signum() * (0.62 * scale + self.rng.range(0.12, 0.38)),
            (feature.1 + self.rng.range(0.15, 0.43)).max(0.82 * scale + 0.48),
            (feature.2 + 0.45 + scale * 0.45).max(0.80),
        );
        self.activity = Activity::Approach(site);
        self.time_left = 35.;
    }

    fn step(
        &mut self,
        sites: &[V; 4],
        claimed: &[bool; 4],
        avoid: V,
        scale: f32,
        feeding: Option<V>,
    ) {
        // Once it has left its station for food, swim back normally instead
        // of applying a station-keeping correction from across the tank.
        if feeding.is_some() && matches!(self.activity, Activity::Linger(_)) {
            self.cruise();
        }
        if feeding.is_none() {
            self.time_left -= DT;
            let distance = (self.goal - self.body.p).len();
            match self.activity {
                Activity::Cruise if self.time_left <= 0. || distance < 0.26 => {
                    self.inspect(sites, claimed, scale)
                }
                Activity::Approach(site) if distance < 0.22 => {
                    self.activity = Activity::Linger(site);
                    self.last_site = Some(site);
                    self.time_left = self.traits.linger_seconds * self.rng.range(0.72, 1.38);
                }
                Activity::Approach(_) | Activity::Linger(_) if self.time_left <= 0. => {
                    self.cruise()
                }
                _ => {}
            }
        }
        let b = &mut self.body;
        let delta = feeding.unwrap_or(self.goal) - b.p;
        let holding = feeding.is_none() && matches!(self.activity, Activity::Linger(_));
        let aim = if feeding.is_some() {
            delta.unit() + avoid
        } else if let Activity::Linger(site) = self.activity {
            // Inspect a leaf face-on, or rest broadside along the branch.
            let look = sites[site] - b.p;
            if site < 2 {
                V(look.0, look.1 * 0.15, look.2 * 0.27)
            } else {
                look
            }
        } else {
            delta.unit() + avoid
        };
        let turn = shortest(aim.2.atan2(aim.0) - b.yaw);
        let turn_rate = if feeding.is_some() { 1.75 } else { 0.95 };
        b.yaw += turn.clamp(-turn_rate * DT, turn_rate * DT);
        let limit = if feeding.is_some() { 0.96 } else { 0.42 };
        let pitch = aim.1.atan2(aim.0.hypot(aim.2)).clamp(-limit, limit);
        b.pitch += (pitch - b.pitch).clamp(-0.48 * DT, 0.48 * DT);
        let pace = if self.chase > 0. {
            0.96
        } else if feeding.is_some() {
            0.76
        } else {
            self.traits.pace
        };
        let pace = pace * (0.93 + 0.07 * b.beat.cos());
        let speed = if holding {
            0.
        } else {
            pace.min(delta.len() * 0.75) * (0.20 + 0.80 * turn.cos().max(0.))
        };
        b.speed += (speed - b.speed).clamp(-0.58 * DT, 0.32 * DT);
        let mut velocity = b.forward() * b.speed;
        if holding {
            // Pectoral sculling corrects station without turning the body into the correction.
            velocity = velocity + delta * 0.70 + avoid * 0.12;
        }
        b.p = b.p + velocity * DT;
        b.beat += DT * (2.4 + 6.2 * b.speed);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Passage {
    pub start: V,
    pub end: V,
    pub scale: f32,
    pub threat: Option<V>,
}

pub(super) struct Angels {
    fish: [Angel; 3],
    previous: [Body; 3],
    scales: [f32; 3],
    sites: [V; 4],
}

impl Angels {
    pub fn new(fish: &[Fish]) -> Self {
        let starts = [
            V(-1.35, 2.05, 1.90),
            V(-2.1, 1.85, 1.15),
            V(2.65, 2.45, 2.05),
        ];
        let previous = std::array::from_fn(|i| Body {
            p: starts[i],
            yaw: [0.08, -0.15, 3.05][i],
            pitch: 0.,
            speed: 0.20,
            beat: fish[i].phase,
        });
        let individuals = std::array::from_fn(|i| {
            let mut a = Angel {
                meal: None,
                chew: 0.,
                chase: 0.,
                chase_cooldown: 0.,
                intruder: V::default(),
                body: previous[i],
                traits: INDIVIDUALS[i],
                activity: Activity::Cruise,
                goal: starts[i],
                time_left: 0.,
                last_site: None,
                rng: Rng::new([43591, 72853, 18397][i]),
            };
            a.cruise();
            a.time_left *= [0.48, 0.25, 0.80][i];
            a
        });
        Self {
            fish: individuals,
            previous,
            scales: std::array::from_fn(|i| fish[i].scale),
            sites: habitat::angelfish_landmarks(),
        }
    }

    pub fn step(&mut self, food: &mut Food, tetras: &Tetras) {
        self.previous = self.fish.each_ref().map(|a| a.body);
        let activities = self.fish.each_ref().map(|a| a.activity);
        for (i, a) in self.fish.iter_mut().enumerate() {
            let mut claimed = [false; 4];
            let mut avoid = V::default();
            for (j, body) in self.previous.iter().enumerate() {
                if i == j {
                    continue;
                }
                if let Activity::Approach(site) | Activity::Linger(site) = activities[j] {
                    claimed[site] = true;
                }
                let gap = a.body.p - body.p;
                let clearance = 0.80 * (self.scales[i] + self.scales[j]);
                avoid = avoid + gap.unit() * (1. - gap.len() / clearance).max(0.) * 2.1;
            }
            a.chew = (a.chew - DT).max(0.);
            a.chase = (a.chase - DT).max(0.);
            a.chase_cooldown = (a.chase_cooldown - DT).max(0.);
            let meal = if a.chew == 0. {
                food.target(Eater::Angel, a.body.p, 4.0, a.meal, |g| {
                    !g.settled && g.p.1 > 0.74
                })
            } else {
                None
            };
            a.meal = meal.map(|(id, _)| id);
            let feeding = meal.map(|(_, g)| {
                if a.chase_cooldown == 0.
                    && (g.p - a.body.p).len() < 1.65
                    && let Some(rival) = tetras.contender(g.p, a.body.p)
                {
                    a.intruder = rival;
                    a.chase = 0.9;
                    a.chase_cooldown = 4.5;
                }
                if a.chase > 0. { a.intruder } else { g.p }
            });
            if meal.is_none() {
                a.chase = 0.;
            }
            a.step(&self.sites, &claimed, avoid, self.scales[i], feeding);
        }

        for i in 1..self.fish.len() {
            let (earlier, rest) = self.fish.split_at_mut(i);
            for (j, other) in earlier.iter_mut().enumerate() {
                let shift = closing_excess(
                    self.previous[i].p - self.previous[j].p,
                    rest[0].body.p - other.body.p,
                    0.55 * (self.scales[i] + self.scales[j]),
                );
                rest[0].body.p = rest[0].body.p + shift * 0.5;
                other.body.p = other.body.p - shift * 0.5;
            }
        }
        for (i, a) in self.fish.iter_mut().enumerate() {
            if a.chase == 0.
                && let Some(id) = a.meal
                && food.bite(
                    id,
                    a.body.p + a.body.forward() * (0.45 * self.scales[i]),
                    0.15,
                    Eater::Angel,
                )
            {
                food.bites.push((super::Species::Angel, i, id));
                a.chew = 4.8;
                a.meal = None;
            }
        }
    }

    pub fn passages(&self) -> [Passage; 3] {
        std::array::from_fn(|i| Passage {
            start: self.previous[i].p,
            end: self.fish[i].body.p,
            scale: self.scales[i],
            threat: (self.fish[i].chase > 0.).then_some(self.fish[i].intruder),
        })
    }

    pub fn sample(&self, time: f64, blend: f32, fish: &[Fish], out: &mut [Pose]) {
        for (i, (f, pose)) in fish.iter().zip(out).enumerate() {
            *pose = self.previous[i].pose(self.fish[i].body, blend, f, time, |speed| {
                0.10 + 1.32 * speed
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fish::Shoal, mesh::Mesh};

    #[test]
    fn individuals_reach_features_and_keep_their_distinct_habits() {
        let mut shoal = Shoal::new(&mut Mesh::default());
        let angels = &mut shoal.angels;
        let mut visits = [[0; 4]; 3];
        let mut cruising = [0; 3];
        let mut long_stays = [0; 3];
        let mut still_ticks = [0; 3];
        for _ in 0..(8 * 600) {
            let previous = angels.fish.each_ref().map(|a| a.activity);
            angels.step(&mut shoal.food, &shoal.tetras);
            for (i, a) in angels.fish.iter().enumerate() {
                let p = a.body.p;
                assert!(
                    p.0.abs() < 4.5 && (0.7..3.65).contains(&p.1) && (0.18..3.15).contains(&p.2),
                    "fish {i} at {p:?}"
                );
                if let Activity::Linger(site) = a.activity {
                    if a.activity != previous[i] {
                        visits[i][site] += 1;
                        assert!((a.goal - p).len() < 0.25);
                    }
                    if (p - angels.previous[i].p).len() < DT * 0.075 {
                        still_ticks[i] += 1;
                        long_stays[i] = long_stays[i].max(still_ticks[i]);
                    } else {
                        still_ticks[i] = 0;
                    }
                } else {
                    still_ticks[i] = 0;
                }
                if a.activity == Activity::Cruise {
                    cruising[i] += 1;
                }
            }
        }
        let wood = |i: usize| visits[i][0] + visits[i][1];
        let leaves = |i: usize| visits[i][2] + visits[i][3];
        assert!(leaves(0) > wood(0) && wood(1) > leaves(1));
        assert!(long_stays[1] > 8 * 7 && long_stays[1] > 2 * long_stays[2]);
        assert!(cruising[2] > cruising[0] && cruising[2] > cruising[1]);
        assert!(long_stays.iter().all(|&ticks| ticks >= 8));
    }
}
