//! Angelfish alternate open-water glides with visits to particular branches and plants.
use super::{
    Fish, Pose, Species,
    behaviour::{Body, Stroke, closing_excess},
    gaze::{Attention, Gaze},
};
use crate::aquarium::DT;
use crate::food::{Eater, Food};
use crate::{
    habitat,
    math::{Rng, V},
    population::{ANGELS, AngelProfile},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Cruise,
    Approach(usize),
    Linger(usize),
}

const COUNT: usize = ANGELS.len();

// A change in flow works its way down the filaments over several simulation
// ticks. Keep this history independent of frame rate and observation camera.
struct PelvicFlow {
    previous: [f32; 4],
    current: [f32; 4],
}

impl PelvicFlow {
    fn new(speed: f32) -> Self {
        let current = [speed, 0., speed, 0.];
        Self {
            previous: current,
            current,
        }
    }

    fn step(&mut self, speed: f32, yaw_rate: f32) {
        self.previous = self.current;
        let near = 1. - (-DT / 0.16).exp();
        let far = 1. - (-DT / 0.31).exp();
        for (i, target) in [speed, yaw_rate].into_iter().enumerate() {
            self.current[i] += (target - self.previous[i]) * near;
            self.current[i + 2] += (self.previous[i] - self.previous[i + 2]) * far;
        }
    }

    fn sample(&self, blend: f32) -> [f32; 4] {
        std::array::from_fn(|i| self.previous[i] + (self.current[i] - self.previous[i]) * blend)
    }
}

struct Angel {
    gaze: Gaze,
    pelvic: PelvicFlow,
    meal: Option<usize>,
    chew: f32,
    chase: f32,
    chase_cooldown: f32,
    intruder: V,
    body: Body,
    stroke: Stroke,
    previous_stroke: Stroke,
    traits: AngelProfile,
    activity: Activity,
    goal: V,
    time_left: f32,
    last_site: Option<usize>,
    rng: Rng,
}

impl Angel {
    fn new(profile: AngelProfile) -> Self {
        let speed = 0.20;
        let stroke = Stroke {
            amplitude: 0.10 + 1.32 * speed,
            ..Stroke::default()
        };
        let mut angel = Self {
            gaze: Gaze::new(profile.phase),
            pelvic: PelvicFlow::new(speed),
            stroke,
            previous_stroke: stroke,
            meal: None,
            chew: 0.,
            chase: 0.,
            chase_cooldown: 0.,
            intruder: V::default(),
            body: Body {
                p: profile.start,
                yaw: profile.yaw,
                pitch: 0.,
                yaw_rate: 0.,
                pitch_rate: 0.,
                speed,
                beat: profile.phase,
            },
            traits: profile,
            activity: Activity::Cruise,
            goal: profile.start,
            time_left: 0.,
            last_site: None,
            rng: Rng::new(profile.seed),
        };
        angel.cruise();
        angel.time_left *= profile.initial_cruise;
        angel
    }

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

    fn station_floor(&self) -> f32 {
        0.82 * self.traits.scale + 0.48
    }

    fn inspect(&mut self, sites: &[V; 4], claimed: &[bool; 4]) {
        let scale = self.traits.scale;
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
            (feature.1 + self.rng.range(0.15, 0.43)).max(self.station_floor()),
            (feature.2 + 0.45 + scale * 0.45).max(0.80),
        );
        self.activity = Activity::Approach(site);
        self.time_left = 35.;
    }

    // A point directly above or below the fish has no reliable bearing.
    // Fade from forward swimming to station keeping over half a body length.
    fn sculling(&self, delta: V) -> f32 {
        if matches!(self.activity, Activity::Linger(_)) {
            return 1.;
        }
        let horizontal = delta.0.hypot(delta.2) / self.traits.scale;
        let t = ((0.60 - horizontal) / (0.60 - 0.14)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    fn step(&mut self, sites: &[V; 4], claimed: &[bool; 4], mut avoid: V, feeding: Option<V>) {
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
                    self.inspect(sites, claimed)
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
        let attention = match feeding {
            Some(rival) if self.chase > 0. => Attention::Rival(rival),
            Some(grain) => Attention::Food(grain),
            None => match self.activity {
                Activity::Cruise => Attention::Cruise,
                Activity::Approach(_) => Attention::Explore,
                Activity::Linger(_) => Attention::Rest,
            },
        };
        self.gaze.step(self.body, self.traits.scale, attention);
        let delta = feeding.unwrap_or(self.goal) - self.body.p;
        // Sinking grains and chases still require a head-on approach.
        let scull = if feeding.is_some() {
            0.
        } else {
            self.sculling(delta)
        };
        // When another angel passes overhead, taper downward avoidance near
        // the lowest inspection height so a passing fish can level off.
        if feeding.is_none() && avoid.1 < 0. {
            avoid.1 *=
                ((self.body.p.1 - self.station_floor()) / (0.5 * self.traits.scale)).clamp(0., 1.);
        }
        let b = &mut self.body;
        let aim = delta.unit() + avoid;
        let horizontal = aim.0.hypot(aim.2);
        let turn = b.bearing(aim) * (horizontal / 0.30).min(1.);
        // Build speed through the arc and ease off before aligning with
        // the food. Close to vertical the horizontal bearing fades out.
        let sweep = 1. + 0.135 * b.beat.cos();
        // Avoid spinning in place over a grain that has just passed
        // under the chin. Faster approaches can use the full tail stroke.
        let drive = (b.speed / 0.44).min(1.);
        let turn_rate = sweep
            * if feeding.is_some() {
                0.84 + 0.90 * drive
            } else {
                1.04
            };
        let mut yaw_rate = turn_rate * turn / turn.hypot(0.63) * (1. - scull);
        let limit = if feeding.is_some() { 0.96 } else { 0.42 };
        let mut pitch = aim.1.atan2(aim.0.hypot(aim.2)).clamp(-limit, limit);
        if scull > 0.
            && let Activity::Approach(site) | Activity::Linger(site) = self.activity
        {
            // Blend angular rates, so opposing travel and viewing directions
            // cannot cancel and flip the heading. Rest broadside along wood.
            let look = sites[site] - b.p;
            let facing = if site < 2 {
                V(look.0, look.1 * 0.15, look.2 * 0.27)
            } else {
                look
            };
            let angle = b.bearing(facing);
            yaw_rate += 0.88 * angle / angle.hypot(0.42) * scull * scull;
            let look_pitch = facing
                .1
                .atan2(facing.0.hypot(facing.2))
                .clamp(-limit, limit);
            let settle = (1. - delta.1.abs() / self.traits.scale).clamp(0., 1.);
            pitch += (look_pitch - pitch) * scull * settle;
        }
        let error = pitch - b.pitch;
        let pitch_rate = 0.51 * sweep * error / error.hypot(0.26);
        b.steer(
            yaw_rate,
            pitch_rate,
            if feeding.is_some() { 4.2 } else { 2.6 },
            1.72,
        );
        let pace = if self.chase > 0. {
            0.96
        } else if feeding.is_some() {
            0.76
        } else {
            self.traits.pace
        };
        let pace = pace * (0.93 + 0.07 * b.beat.cos());
        let speed =
            pace.min(delta.len() * 0.75) * (0.20 + 0.80 * turn.cos().max(0.)) * (1. - scull);
        let change = (speed - b.speed).clamp(-0.58 * DT, 0.32 * DT);
        b.speed += change;
        self.pelvic.step(b.speed, b.yaw_rate);
        // Filter the visual response on the same clock as the manoeuvre.
        self.previous_stroke = self.stroke;
        let brake = (-change / (0.58 * DT)).clamp(0., 1.);
        self.stroke.brake += (brake - self.stroke.brake) * 0.60;
        self.stroke.amplitude = 0.10 + 1.32 * b.speed;
        let mut velocity = b.forward() * b.speed;
        if scull > 0. {
            // Height correction continues even with no forward speed.
            let mut correction = delta * 0.70;
            correction.1 = correction.1.clamp(-0.60 * pace, 0.60 * pace);
            velocity = velocity + (correction + avoid * 0.12) * scull;
        }
        b.p = b.p + velocity * DT;
        b.beat += DT * (2.4 + 6.2 * b.speed);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Passage {
    pub start: V,
    pub end: V,
    pub scale: f32,
    pub threat: Option<V>,
}

pub(crate) struct Angels {
    fish: [Angel; COUNT],
    previous: [Body; COUNT],
    sites: [V; 4],
}

impl Angels {
    pub fn new() -> Self {
        let fish = std::array::from_fn(|i| Angel::new(ANGELS[i]));
        Self {
            previous: fish.each_ref().map(|a| a.body),
            fish,
            sites: habitat::angelfish_landmarks(),
        }
    }

    pub fn step(&mut self, food: &mut Food, contender: impl Fn(V, V) -> Option<V>) {
        self.previous = self.fish.each_ref().map(|a| a.body);
        let neighbours = self.fish.each_ref().map(|a| (a.activity, a.traits.scale));
        for (i, a) in self.fish.iter_mut().enumerate() {
            let mut claimed = [false; 4];
            let mut avoid = V::default();
            for (j, body) in self.previous.iter().enumerate() {
                if i == j {
                    continue;
                }
                if let Activity::Approach(site) | Activity::Linger(site) = neighbours[j].0 {
                    claimed[site] = true;
                }
                let gap = a.body.p - body.p;
                let clearance = 0.80 * (a.traits.scale + neighbours[j].1);
                avoid = avoid + gap.unit() * (1. - gap.len() / clearance).max(0.) * 2.1;
            }
            a.chew = (a.chew - DT).max(0.);
            a.chase = (a.chase - DT).max(0.);
            a.chase_cooldown = (a.chase_cooldown - DT).max(0.);
            let meal = if a.chew == 0. {
                let snout = a.body.p + a.body.forward() * (0.42 * a.traits.scale);
                food.target(Eater::Angel, snout, 4.0, a.meal, |g| {
                    !g.settled && g.p.1 > 0.74
                })
            } else {
                None
            };
            a.meal = meal.map(|(id, _)| id);
            let feeding = meal.map(|(_, g)| {
                if a.chase_cooldown == 0.
                    && (g.p - a.body.p).len() < 1.65
                    && let Some(rival) = contender(g.p, a.body.p)
                {
                    a.intruder = rival;
                    a.chase = 0.9;
                    a.chase_cooldown = 4.5;
                }
                if a.chase > 0. {
                    a.intruder
                } else {
                    g.intercept((g.p - a.body.p).len(), 0.48)
                }
            });
            if meal.is_none() {
                a.chase = 0.;
            }
            a.step(&self.sites, &claimed, avoid, feeding);
        }

        for i in 1..self.fish.len() {
            let (earlier, rest) = self.fish.split_at_mut(i);
            for (j, other) in earlier.iter_mut().enumerate() {
                let shift = closing_excess(
                    self.previous[i].p - self.previous[j].p,
                    rest[0].body.p - other.body.p,
                    0.55 * (rest[0].traits.scale + other.traits.scale),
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
                    super::Species::Angel,
                    i,
                    a.body.mouth(super::Species::Angel, a.traits.scale),
                ) == crate::food::Bite::Swallow
            {
                a.chew = 4.8;
                a.meal = None;
            }
        }
    }

    pub fn passages(&self) -> [Passage; COUNT] {
        std::array::from_fn(|i| Passage {
            start: self.previous[i].p,
            end: self.fish[i].body.p,
            scale: self.fish[i].traits.scale,
            threat: (self.fish[i].chase > 0.).then_some(self.fish[i].intruder),
        })
    }

    pub(super) fn sample(&self, time: f64, blend: f32, fish: &[Fish], out: &mut [Pose]) {
        for (i, (f, pose)) in fish.iter().zip(out).enumerate() {
            let a = &self.fish[i];
            *pose = self.previous[i].pose(
                a.body,
                blend,
                f,
                time,
                a.previous_stroke.lerp(a.stroke, blend),
            );
            pose.pelvic = a.pelvic.sample(blend);
            pose.gaze = a.gaze.sample(Species::Angel, blend);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::shortest;

    #[test]
    fn pelvic_tips_follow_starts_stops_and_reversals_with_a_delay() {
        let mut flow = PelvicFlow::new(0.);
        flow.step(0.4, 0.95);
        let [speed, turn, tip_speed, tip_turn] = flow.sample(0.5);
        assert!(speed > 0. && turn > 0.);
        assert_eq!([tip_speed, tip_turn], [0., 0.]);
        for _ in 0..12 {
            flow.step(0.4, 0.95);
        }
        let cruising = flow.sample(1.);
        flow.step(0., -0.95);
        assert_eq!(cruising, flow.sample(0.));
        let [speed, turn, tip_speed, tip_turn] = flow.sample(1.);
        assert!(tip_speed > speed && speed > 0.);
        assert!(turn < 0. && tip_turn > 0.);
        for _ in 0..24 {
            flow.step(0., 0.);
        }
        assert!(flow.sample(1.).iter().all(|v| v.abs() < 0.001));
    }

    #[test]
    fn appended_profile_initializes_without_a_parallel_table() {
        let mut profiles = ANGELS.to_vec();
        profiles.push(AngelProfile::new(V(3.65, 1.5, 1.4), 51017));
        let fish: Vec<_> = profiles.iter().copied().map(Angel::new).collect();
        for (a, p) in fish.iter().zip(&profiles) {
            assert_eq!((a.body.p - p.start).len(), 0.);
            assert_eq!(a.body.beat, p.phase);
            assert_eq!(a.traits.scale, p.scale);
            assert!(a.time_left > 0.);
            assert_eq!((a.goal - Angel::new(*p).goal).len(), 0.);
        }
    }

    #[test]
    fn a_vertical_approach_settles_facing_the_leaf_from_either_side() {
        let sites = habitat::angelfish_landmarks();
        for height in [-1., 1.] {
            let mut a = Angel::new(ANGELS[0]);
            a.activity = Activity::Approach(2);
            a.goal = V(-1.25, 1.85, 1.65);
            a.time_left = 35.;
            a.body.p = a.goal + V(0., height, 0.);
            a.body.speed = a.traits.pace;
            for _ in 0..(8 * 12) {
                a.step(&sites, &[false; 4], V::default(), None);
                let d = a.goal - a.body.p;
                assert!(d.0.hypot(d.2) < 0.20);
                if a.activity == Activity::Linger(2) {
                    break;
                }
            }
            assert!(a.activity == Activity::Linger(2));
            let look = sites[2] - a.body.p;
            assert!(shortest(look.2.atan2(look.0) - a.body.yaw).abs() < 0.15);
        }
    }

    #[test]
    fn unfed_angels_do_not_circle_at_the_end_of_an_approach() {
        let mut angels = Angels::new();
        let mut food = Food::default();
        let mut rotation = [0.; COUNT];
        for _ in 0..(8 * 600) {
            angels.step(&mut food, |_, _| None);
            for (i, a) in angels.fish.iter().enumerate() {
                if !matches!(a.activity, Activity::Approach(_)) {
                    rotation[i] = 0.;
                    continue;
                }
                // Count both directions so reversing a turn cannot hide a loop.
                let prev = angels.previous[i];
                let d = a.goal - prev.p;
                if d.0.hypot(d.2) < 0.45 * a.traits.scale {
                    rotation[i] += shortest(a.body.yaw - prev.yaw).abs();
                    assert!(
                        rotation[i] < std::f32::consts::TAU,
                        "fish {i} near {:?}",
                        a.goal
                    );
                }
            }
        }
    }

    #[test]
    fn individuals_reach_features_and_keep_their_distinct_habits() {
        let mut angels = Angels::new();
        let mut food = Food::default();
        let mut visits = [[0; 4]; COUNT];
        let mut cruising = [0; COUNT];
        let mut long_stays = [0; COUNT];
        let mut still_ticks = [0; COUNT];
        for _ in 0..(8 * 600) {
            let previous = angels.fish.each_ref().map(|a| a.activity);
            angels.step(&mut food, |_, _| None);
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
