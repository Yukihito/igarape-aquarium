use super::{
    Fish, Pose, Species,
    angel::Passage,
    gaze::{Attention, Gaze},
};
use crate::math::{Rng, V, shortest};
use crate::{
    food::{Bite, Eater, Food, Grain, Mouth},
    habitat::{Relief, bed},
};

use crate::aquarium::DT;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Activity {
    Shoal,
    Explore,
    Hover,
    Return,
}

#[derive(Clone, Copy)]
pub(super) struct Body {
    pub(super) p: V,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) yaw_rate: f32,
    pub(super) pitch_rate: f32,
    pub(super) speed: f32,
    pub(super) beat: f32,
}
impl Body {
    // A target crossing directly behind the tail must not change the
    // chosen side of a U-turn on every tick. Commit only while turning.
    pub(super) fn bearing(self, direction: V) -> f32 {
        let error = shortest(direction.2.atan2(direction.0) - self.yaw);
        if error.abs() > 2.98 && self.yaw_rate.abs() > 0.35 && error * self.yaw_rate < 0. {
            error - error.signum() * std::f32::consts::TAU
        } else {
            error
        }
    }

    // Integrate a linear ramp in angular velocity. The simulator and the
    // renderer use the very same curve, including when the rate crosses zero.
    fn angles(self, yaw_rate: f32, pitch_rate: f32, t: f32) -> (f32, f32) {
        let sweep = |start: f32, end: f32| DT * t * (start + 0.5 * t * (end - start));
        (
            self.yaw + sweep(self.yaw_rate, yaw_rate),
            self.pitch + sweep(self.pitch_rate, pitch_rate),
        )
    }

    pub(super) fn steer(
        &mut self,
        target_yaw_rate: f32,
        target_pitch_rate: f32,
        yaw_accel: f32,
        pitch_accel: f32,
    ) {
        let approach = |rate: f32, target: f32, acceleration: f32| {
            let change = (target - rate) * 0.55;
            let limit = acceleration * DT;
            rate + change * limit / change.hypot(limit)
        };
        let yaw_rate = approach(self.yaw_rate, target_yaw_rate, yaw_accel);
        let pitch_rate = approach(self.pitch_rate, target_pitch_rate, pitch_accel);
        (self.yaw, self.pitch) = self.angles(yaw_rate, pitch_rate, 1.);
        self.yaw_rate = yaw_rate;
        self.pitch_rate = pitch_rate;
    }

    pub(super) fn forward(self) -> V {
        let (s, c) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        V(c * flat, up, s * flat)
    }
    pub(super) fn mouth(&self, kind: Species, scale: f32) -> Mouth {
        let lips = kind.lips(self.p, self.yaw, self.pitch, scale, kind.gape());
        let forward = self.forward();
        // Suction acts in front of the lips. A grain beside the cheek
        // must not pass through the head, even during a tight turn.
        let (offset, reach) = if kind == Species::Angel {
            (0.45, 0.15)
        } else {
            (0.49, 0.12)
        };
        Mouth {
            lips,
            forward,
            centre: self.p + forward * (scale * offset),
            reach,
            gape: kind.gape() * scale,
        }
    }
    pub(super) fn pose(self, to: Body, blend: f32, fish: &Fish, time: f64, stroke: Stroke) -> Pose {
        let p = self.p.lerp(to.p, stroke.travel(blend));
        let speed = self.speed + (to.speed - self.speed) * blend;
        let mut breathing = fish.breathing(time as f32);
        let (yaw, pitch) = self.angles(to.yaw_rate, to.pitch_rate, blend);
        breathing[2] = self.yaw_rate + (to.yaw_rate - self.yaw_rate) * blend;
        breathing[3] = super::pectoral::spread(fish.kind, speed, stroke.brake);
        Pose {
            center: [p.0, p.1, p.2, fish.scale],
            attitude: [
                yaw,
                pitch,
                self.beat + (to.beat - self.beat) * blend,
                stroke.amplitude,
            ],
            breathing,
            ..Pose::default()
        }
    }
}

fn open_water(p: V) -> V {
    // Keep inspection points in the open channel in front of the driftwood.
    V(
        p.0.clamp(-4.45, 4.45),
        p.1.clamp(1.05, 3.90),
        p.2.clamp(0.25, 3.15),
    )
}

// Leave a buffer beyond the preferred swimming lanes so a fish at the edge
// can still give way. Wall steering draws it back into the channel afterwards.
fn tank_bounds(p: V, diving: bool) -> V {
    let floor = if diving { bed(p.0, p.2) + 0.13 } else { 0.76 };
    V(
        p.0.clamp(-4.9, 4.9),
        // Leave room for an upward strike below the feeding surface.
        p.1.clamp(floor, 4.72),
        p.2.clamp(0.02, 3.48),
    )
}

#[derive(Clone, Copy, Default)]
pub(super) struct Stroke {
    pub(super) amplitude: f32,
    pub(super) brake: f32,
    pub(super) surge: f32,
}
impl Stroke {
    // Move a little more of the distance into the first flick. The
    // correction and its slope vanish at both ends of the step. Its
    // derivative peaks at 1 in the middle and never drops below -0.8.
    fn travel(self, t: f32) -> f32 {
        let window = 4. * t * (1. - t);
        t + self.surge * (t - 0.5) * window * window
    }

    pub(super) fn lerp(self, to: Self, blend: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * blend;
        Self {
            amplitude: mix(self.amplitude, to.amplitude),
            brake: mix(self.brake, to.brake),
            surge: to.surge,
        }
    }
}

struct Agent {
    gaze: Gaze,
    meal: Option<usize>,
    aim: Option<usize>,
    challenge_time: f32,
    closest: f32,
    stalled: f32,
    disengage: f32,
    flight: V,
    chew: f32,
    recoil: f32,
    retreat: f32,
    search_floor: f32,
    diving: bool,
    scale: f32,
    yielding: V,
    forward_speed: f32,
    body: Body,
    mode: Activity,
    goal: V,
    boldness: f32,
    stamina: f32,
    curiosity: f32,
    tired: f32,
    isolation: f32,
    bout_left: f32,
    thrust: f32,
    pushing: bool,
    steering_phase: f32,
    effort: f32,
    stroke: Stroke,
    previous_stroke: Stroke,
}

impl Agent {
    fn prepare_meal(&mut self, angels: &[Passage]) {
        let p = self.body.p;
        self.disengage = (self.disengage - DT).max(0.);
        self.chew = (self.chew - DT).max(0.);
        self.retreat = (self.retreat - DT).max(0.);
        self.search_floor = (self.search_floor - DT).max(0.);
        self.flight = V::default();
        for large in angels {
            // Only the intruder and its immediate neighbours abandon a
            // meal. Other lanes still give way through yield_to_angels.
            if let Some(rival) = large.threat
                && (rival - p).len() < 0.85
                && (large.end - p).len() < 1.75
            {
                self.flight = self.flight + (p - large.end).unit();
                self.retreat = 1.8;
                self.search_floor = 32.;
            }
        }
        self.recoil = (self.recoil - DT).max(0.);
    }

    fn find_food(&self, food: &Food) -> Option<(usize, f32)> {
        if self.chew > 0. || self.retreat > 0. || self.disengage > 0. {
            return None;
        }
        let floor = self.search_floor > 0.;
        let p = self.body.p;
        let forward = self.body.forward();
        let snout = p + forward * (0.48 * self.scale);
        food.candidate(
            Eater::Tetra,
            snout,
            if floor { 4.1 } else { 2.25 },
            self.meal,
            |g| {
                if g.held {
                    return (floor && (g.p - p).len() < 1.6 + self.boldness * 0.5).then_some(0.);
                }
                let gap = (g.p - snout).len();
                if floor && !g.settled && g.p.1 >= 1.15 && gap >= 1.6 * self.scale {
                    return None;
                }
                if !g.drifting() {
                    return Some(0.);
                }
                // A flake may fall past a closer fish while it turns.
                // Penalise the distance lost to turning at the predicted
                // intercept, fading to zero for a straight run or close snap.
                let aim = g.intercept(gap, 0.15) - snout;
                Some(0.85 * (aim.len() - aim.dot(forward)))
            },
        )
    }

    fn choose_food(&mut self, kind: Species, food: &mut Food) -> Option<Grain> {
        let target = self.find_food(food);
        let elapsed = std::mem::take(&mut self.challenge_time);
        let previous = self.meal.take();
        let Some((id, _)) = target else {
            if elapsed > 0. {
                self.mode = Activity::Return;
            }
            return None;
        };
        let grain = food.grain(id).unwrap();
        if !grain.held {
            // Measure the closest approach across ticks, not just the
            // last step. Circling in place must not renew the pursuit.
            let gap = grain.lip_gap(self.body.mouth(kind, self.scale)).len();
            if previous != Some(id) || self.recoil > 0. || gap + 0.04 < self.closest {
                self.closest = gap;
                self.stalled = 0.;
            } else {
                self.stalled += DT;
                if self.stalled >= 1.35 + self.boldness * 0.65 {
                    self.disengage = 2.75;
                    self.mode = Activity::Return;
                    return None;
                }
            }
        } else {
            // Allow one approach, even if the shrimp keeps the grain out of reach.
            let continuing = previous == Some(id) && elapsed > 0.;
            if continuing
                && (grain.reachable(self.body.mouth(kind, self.scale))
                    || elapsed >= 1.9 + self.boldness * 0.7)
            {
                self.mode = Activity::Return;
                return None;
            }
            self.challenge_time = if continuing { elapsed + DT } else { DT };
        }
        self.meal = Some(id);
        Some(food.claim(Eater::Tetra, id))
    }

    fn decide(&mut self, centre: V, nearest: f32, rng: &mut Rng) {
        let p = self.body.p;
        let group_distance = (centre - p).len();
        let alone = nearest > 1.35 || group_distance > 2.15;
        self.isolation = (self.isolation + DT * if alone { 1. } else { -1.8 }).max(0.);
        self.tired = (self.tired
            + DT * if self.mode == Activity::Hover {
                -0.20
            } else {
                (0.008 + 0.038 * self.body.speed) / self.stamina
            })
        .clamp(0., 1.2);
        self.curiosity = (self.curiosity
            + DT * if self.mode == Activity::Explore {
                -0.17
            } else if self.mode == Activity::Shoal {
                0.018 + 0.030 * self.boldness
            } else {
                0.
            })
        .clamp(0., 1.1);

        match self.mode {
            Activity::Shoal if self.tired >= 1. => {
                self.mode = Activity::Hover;
                self.goal = open_water(p + self.body.forward() * 0.18);
            }
            Activity::Shoal if self.curiosity >= 1. && nearest < 1.45 => {
                self.mode = Activity::Explore;
                // Cross the school's heading towards an independent point of interest.
                let angle =
                    self.body.yaw + rng.range(0.85, 2.15) * if rng.f() < 0.5 { -1. } else { 1. };
                let reach = rng.range(1.35, 2.4) + self.boldness * 0.45;
                self.goal = open_water(
                    p + V(
                        reach * angle.cos(),
                        rng.range(-0.95, 0.78),
                        reach * angle.sin(),
                    ),
                );
            }
            Activity::Explore
                if self.curiosity < 0.14 || self.isolation > 3.0 + 2.2 * self.boldness =>
            {
                self.curiosity = rng.range(0., 0.19);
                self.mode = Activity::Return;
            }
            Activity::Hover if self.tired < 0.18 || self.isolation > 4. + 2.7 * self.boldness => {
                self.mode = Activity::Return;
                // Allow partial recovery after an interrupted pause.
                self.tired = self.tired.min(0.65);
            }
            Activity::Shoal if self.isolation > 1.4 => self.mode = Activity::Return,
            Activity::Return if group_distance < 1.9 && nearest < 1.15 => {
                self.isolation = 0.;
                self.mode = Activity::Shoal;
            }
            _ => {}
        }

        self.bout_left -= DT;
        if self.bout_left <= 0. {
            self.bout_left = rng.range(0.55, 1.65);
            self.thrust = rng.range(0.68, 1.24);
        }
    }

    fn yield_to_angels(&mut self, angels: &[Passage]) {
        let b = self.body;
        let mut steering = V::default();
        for large in angels {
            let gap = b.p - large.start;
            let room = 0.90 * (self.scale + large.scale) + 0.62;
            let relative = b.forward() * b.speed - (large.end - large.start) / DT;
            let ahead = (-gap.dot(relative) / relative.dot(relative).max(0.001)).clamp(0., 1.25);
            let pass = gap + relative * ahead;
            let pressure = (1. - pass.len() / room).clamp(0., 1.);
            if pressure > 0. {
                // Keep a lateral component in a head-on encounter. Prefer the
                // side already being passed on, or available depth on a tie.
                let f = b.forward();
                let side = V(-f.2, 0., f.0).unit();
                let lateral = gap.dot(side);
                let bias = if lateral.abs() > 0.12 {
                    lateral
                } else if self.yielding.dot(side).abs() > 0.12 {
                    self.yielding.dot(side)
                } else {
                    (V(0., 2.2, 1.55) - b.p).dot(side)
                };
                let escape = (pass.unit() + gap.unit() * 0.55 + side * bias.signum() * 0.68).unit();
                steering = steering + escape * (5.8 * pressure);
            }
        }
        // A gradual release keeps the fish on its passing arc after the
        // closest point, even if its original route still points at the angel.
        let response = if steering.len() > self.yielding.len() {
            0.52
        } else {
            0.23
        };
        self.yielding = self.yielding.lerp(steering, response);
    }

    // Leave room for a turn, including the swept tail, plus the error of
    // the rock height samples and the short chord between simulation ticks.
    fn rock_room(&self) -> f32 {
        0.81 * self.scale + 0.06
    }

    fn skirt_rocks(&self, rocks: &Relief) -> V {
        let room = self.rock_room();
        let look = 0.32 + 0.38 * self.body.speed;
        let Some(gap) = rocks.offset(self.body.p, room + look) else {
            return V::default();
        };
        let normal = gap.unit();
        let closing = (-normal.dot(self.body.forward())).clamp(0., 1.);
        let near = (1. - (gap.len() - room) / look).clamp(0., 1.);
        // Lead into an arc above a head-on face. Release the bias as soon
        // as the fish is running alongside the rock.
        (normal + V::UP * (0.60 * closing)) * (near * near * (0.7 + 4.3 * closing))
    }

    fn swim(&mut self, kind: Species, desired: V, pace: f32, repulsion: V) {
        self.previous_stroke = self.stroke;
        // If a shoalmate blocks the lane, brake and steer around it. A
        // backwards separation force alone shouldn't request a U-turn.
        let forward = self.body.forward();
        let blocked = (-repulsion.dot(forward)).max(0.);
        let direction = desired + repulsion + forward * (0.85 * blocked) + self.yielding;
        let horizontal = direction.0.hypot(direction.2);
        let pressure = self.yielding.len();
        let urgent = if self.meal.is_some() || self.retreat > 0. {
            1.
        } else {
            (pressure * 0.6 + repulsion.len() * 0.35).min(1.)
        };
        let b = &mut self.body;
        // Opposing neighbours or a nearly vertical goal give a poor bearing.
        // Let the fish finish its arc instead of snapping to a new heading.
        let turn = b.bearing(direction) * (horizontal / 0.42).min(1.);
        let hovering = self.meal.is_none() && self.mode == Activity::Hover && pressure < 0.20;
        // A firm tail stroke can redirect the body; a gliding fish holds
        // its course more readily unless a close pass demands a turn.
        let agility = if hovering {
            0.60
        } else {
            0.94 + 0.67 * urgent + 0.86 * self.effort
        };
        // Steering follows the slower effort cycle. Sampling the rapid
        // caudal wave here at 8 Hz would alias it into spurious turns.
        let sweep = 1. + 0.14 * self.steering_phase.cos();
        let yaw = agility * sweep * turn / turn.hypot(0.84);
        let pace = pace.max((pressure * 0.37).min(0.94));
        let speed = (pace * self.thrust + 0.25 * repulsion.len()).min(1.45)
            * (1. - 0.52 * blocked.min(1.))
            * (1. - 0.65 * (turn.abs() / 2.).min(1.));
        self.propulsion(kind, speed);
        let b = &mut self.body;
        // Use actual forward travel after crowd and wall corrections,
        // not just the speed requested by a kick. A hovering fish levels
        // gently instead of pivoting on the spot to follow a vertical goal.
        let travel = self.forward_speed.min(b.speed) / self.scale;
        let t = ((travel - 0.15) / 0.72).clamp(0., 1.);
        let glide = t * t * (3. - 2. * t);
        let feeding = self.meal.is_some();
        let tilt = if feeding { 1.16 } else { 0.50 };
        let target = direction.1.atan2(horizontal).clamp(-tilt, tilt);
        let trim = if feeding { b.pitch } else { 0.06 * target };
        let error = trim + glide * (target - trim) - b.pitch;
        let pitch_limit = 0.15 + glide * if feeding { 0.92 } else { 0.64 };
        let pitch = pitch_limit * error / error.hypot(0.31);
        b.steer(yaw, pitch, 5.6 + 1.7 * urgent, 2.9 + 1.2 * urgent);
        // Brake with the pectorals and ease back a little, keeping the
        // head trained on the fragment. Never reverse the body heading.
        let speed = if self.recoil > 0. && feeding {
            let pull = (self.recoil / 0.23).min(1.);
            self.stroke.brake = self.stroke.brake.max(pull);
            self.effort *= 0.42;
            self.stroke.amplitude *= 0.42;
            b.speed *= 0.28;
            b.speed - 0.25 * pull
        } else {
            b.speed
        };
        b.p = tank_bounds(b.p + b.forward() * (DT * speed), self.diving);
    }

    // Floor searching and lane reservations affect pursuit, not the
    // last flick of the fins when a flake is already at the mouth.
    fn can_strike(&self, food: &Food) -> bool {
        self.recoil == 0. && self.chew == 0. && self.retreat == 0. && food.count > 0
    }

    fn strike_target(&self, kind: Species, food: &Food) -> Option<usize> {
        if !self.can_strike(food) {
            return self.meal;
        }
        let mouth = self.body.mouth(kind, self.scale);
        if self
            .meal
            .and_then(|id| food.grain(id))
            .is_some_and(|g| g.lip_gap(mouth).len() < 0.15)
        {
            return self.meal;
        }
        food.passing_grain(mouth).or(self.meal)
    }

    fn strike(&mut self, kind: Species, i: usize, from: Body, food: &mut Food) {
        if !self.can_strike(food) {
            return;
        }
        let mouth = |t| {
            let mut b = from;
            b.p = from.p.lerp(self.body.p, self.stroke.travel(t));
            (b.yaw, b.pitch) = from.angles(self.body.yaw_rate, self.body.pitch_rate, t);
            b.mouth(kind, self.scale)
        };
        match food.strike(self.aim, kind, i, mouth) {
            Some((id, Bite::Peck)) => {
                if self.meal != Some(id) {
                    self.meal = Some(id);
                    self.search_floor = 0.;
                    self.disengage = 0.;
                    self.challenge_time = 0.;
                }
                self.recoil = 0.39 - 0.14 * self.boldness + 0.035 * self.steering_phase.sin();
            }
            Some((_, Bite::Swallow)) => {
                self.meal = None;
                self.chew = 5.0 + 4. * self.boldness;
            }
            _ => {}
        }
    }

    // Use the last fraction of a body length to line up a peck. The
    // pectorals can trim across a sinking grain's path, but the fish
    // still has to turn and swim, and other animals can block the run.
    fn approach_grain(&mut self, kind: Species, start: V, grain: &Grain) {
        let mouth = self.body.mouth(kind, self.scale);
        let f = mouth.forward;
        let gap = grain.lip_gap(mouth);
        // Start aligning sooner on a moving target. Spend more of the
        // same travel budget on closing the last gap before it sinks past.
        let (range, thrust) = if grain.settled {
            (0.72, 0.052)
        } else {
            (0.94, 0.088)
        };
        let reach = range * self.scale;
        if grain.held || gap.len() >= reach || (grain.p - start).dot(f) < 0.24 * self.scale {
            return;
        }
        let alignment = ((reach - gap.len()) / (0.32 * self.scale)).min(1.);
        let along = gap.dot(f);
        let lateral = gap - f * along;
        let trim = lateral * (DT * 0.76 / lateral.len().max(DT * 0.76));
        let advance = if self.recoil > 0. {
            // A descending pellet can catch up with an upward-facing
            // fish. Keep the lips clear while the pectorals brake.
            (along - 0.10 * self.scale).clamp(-DT * 0.52, 0.)
        } else {
            along.clamp(-0.095, thrust)
        };
        let step = self.body.p - start + (trim + f * advance) * alignment;
        let limit = DT * 1.35;
        self.body.p = tank_bounds(start + step * (limit / step.len().max(limit)), self.diving);
    }

    fn propulsion(&mut self, kind: Species, speed: f32) {
        let b = &mut self.body;
        let was_pushing = self.pushing;
        // Hysteresis lets a fish coast past its cruising speed before the
        // next kick. Rummies leave a longer gap between stronger kicks.
        let rummy = kind == Species::Rummy;
        let margin = if rummy { 0.23 } else { 0.13 };
        let peak = (speed * (1. + margin)).min(1.45);
        if b.speed >= peak || speed < 0.045 {
            self.pushing = false;
        } else if b.speed < speed * (1. - margin) {
            self.pushing = true;
        }
        let drag = b.speed * 0.72;
        let brake = ((b.speed - peak) * 4.).clamp(0., 1.);
        let delta_speed = if self.pushing {
            (peak - b.speed).min(DT * if rummy { 1.16 } else { 0.88 })
        } else {
            -(drag + 1.10 * brake).min(1.35) * DT
        };
        b.speed = (b.speed + delta_speed).max(0.);
        let effort = if self.pushing {
            (0.40 + 0.65 * speed + 0.32 * delta_speed / DT).min(1.22) * (speed / 0.24).min(1.)
        } else if rummy {
            0.065
        } else {
            0.14
        };
        self.stroke.brake += (brake - self.stroke.brake) * 0.6;
        self.effort += (effort - self.effort) * 0.71;
        self.steering_phase += DT * (2.4 + 14. * self.effort);

        // A kick can contain several full tail cycles. Use speed in body
        // lengths/s, with a little extra cadence under acceleration.
        let lengths = b.speed / self.scale;
        let drive = (delta_speed / DT).clamp(0., 1.);
        let hz = (5.1 + 1.65 * lengths + 0.9 * drive).min(10.8);
        b.beat += DT * TAU * hz;
        // Narrow active strokes. Leave the tail almost straight between
        // kicks, but keep paddling on a fast run even as thrust eases.
        let cruise = ((lengths - 1.25) / 1.2).clamp(0., 1.);
        self.stroke.amplitude = if self.pushing {
            (0.32 + 0.105 * lengths + 0.09 * drive).min(0.69) * (speed / 0.22).min(1.)
        } else {
            (0.012 * lengths.min(1.) + 0.39 * cruise) * (1. - brake)
        };
        self.stroke.surge = if was_pushing { 0. } else { 0.52 * drive };
    }

    fn stroke_at(&self, t: f32) -> Stroke {
        let from = self.previous_stroke.amplitude;
        let to = self.stroke.amplitude;
        // Load the tail before peak thrust and feather it on release.
        let ramp = if to > from { 0.48 } else { 0.85 };
        let u = (t / ramp).min(1.);
        Stroke {
            amplitude: from + (to - from) * u * u * (3. - 2. * u),
            ..self.previous_stroke.lerp(self.stroke, t)
        }
    }
}

struct Group {
    kind: Species,
    agents: Vec<Agent>,
    previous: Vec<Body>,
    velocities: Vec<V>,
    rng: Rng,
    waypoint: V,
    leg_left: f32,
}
impl Group {
    fn new(kind: Species, fish: &[Fish]) -> Self {
        let cardinal = kind == Species::Cardinal;
        let plan = if cardinal {
            crate::population::CARDINAL
        } else {
            crate::population::RUMMY
        };
        let mut rng = Rng::new(plan.behaviour_seed);
        let level = if cardinal { 1.85 } else { 2.65 };
        let depth = if cardinal { 1.65 } else { 0.85 };
        // Stagger the two schools across the channel, above and below
        // the angelfish. They swim towards each other on the first leg.
        let start = if cardinal {
            V(-1.06, -0.22, 0.27)
        } else {
            V(1.43, 0.58, 0.27)
        };
        let mut agents = Vec::with_capacity(fish.len());
        for (i, f) in fish.iter().enumerate() {
            let x = (i as f32 / fish.len() as f32 - 0.5) * 3.15 + rng.range(-0.18, 0.18);
            let p = open_water(V(x, level, depth) + f.offset + start);
            let body = Body {
                p,
                yaw: (if cardinal { 0.1 } else { 3.0 }) + f.offset.2 * 0.46,
                pitch: 0.,
                yaw_rate: 0.,
                pitch_rate: 0.,
                speed: 0.34,
                beat: f.phase,
            };
            agents.push(Agent {
                gaze: Gaze::new(f.phase),
                meal: None,
                aim: None,
                challenge_time: 0.,
                closest: f32::INFINITY,
                stalled: 0.,
                disengage: 0.,
                flight: V::default(),
                chew: 0.,
                recoil: 0.,
                retreat: 0.,
                search_floor: 0.,
                diving: false,
                scale: f.scale,
                yielding: V::default(),
                forward_speed: body.speed,
                body,
                mode: Activity::Shoal,
                goal: p,
                boldness: f.boldness,
                stamina: rng.range(0.76, 1.30),
                curiosity: rng.range(0.02, 1.10),
                tired: rng.range(0.02, 1.09),
                isolation: 0.,
                bout_left: 0.,
                thrust: 1.,
                pushing: false,
                steering_phase: f.phase,
                effort: 0.,
                stroke: Stroke::default(),
                previous_stroke: Stroke::default(),
            });
        }
        let previous = agents.iter().map(|a| a.body).collect();
        Self {
            kind,
            agents,
            previous,
            velocities: vec![V::default(); fish.len()],
            rng,
            waypoint: V(if cardinal { 2.9 } else { -2.75 }, level, depth),
            leg_left: 10.,
        }
    }

    fn snapshot(&mut self) {
        for (i, a) in self.agents.iter_mut().enumerate() {
            // Wrap only before saving the start, never the end. Interpolate
            // the full advance even when it exceeds one turn per tick.
            a.body.beat = a.body.beat.rem_euclid(TAU);
            self.previous[i] = a.body;
            self.velocities[i] = a.body.forward() * a.body.speed;
        }
    }

    fn step(
        &mut self,
        others: impl Iterator<Item = V> + Clone,
        angels: &[Passage],
        food: &Food,
        rocks: &Relief,
    ) {
        let mut centre = V::default();
        let mut members = 0;
        let mut heading = V::default();
        for a in &self.agents {
            if a.mode == Activity::Shoal {
                centre = centre + a.body.p;
                heading = heading + a.body.forward();
                members += 1;
            }
        }
        if members == 0 {
            centre = self.previous.iter().fold(V::default(), |p, b| p + b.p);
            members = self.previous.len();
        }
        centre = centre / members as f32;
        self.leg_left -= DT;
        if self.leg_left <= 0. || (self.waypoint - centre).len() < 0.95 {
            let level = if self.kind == Species::Cardinal {
                1.85
            } else {
                2.65
            };
            self.waypoint = V(
                self.rng.range(-3.4, 3.4),
                level + self.rng.range(-0.48, 0.44),
                self.rng.range(0.65, 2.15),
            );
            self.leg_left = self.rng.range(5.2, 12.5);
        }
        let travel = (self.waypoint - centre).unit();
        // Tighten on a shared run. When the leaders turn, the rear of
        // the shoal has space to fan out and follow on a wider arc.
        // Mean heading length measures agreement, independent of group size.
        let order = heading.len() / members as f32;
        let cohesion = if self.kind == Species::Rummy {
            0.76
        } else {
            0.46
        } + 0.24 * order;
        let axis = V(heading.0, 0., heading.2).unit();
        for (i, a) in self.agents.iter_mut().enumerate() {
            let p = a.body.p;
            let schooling =
                a.mode == Activity::Shoal && a.meal.is_none() && a.retreat <= 0. && p.1 >= 0.76;
            let spacing = if schooling {
                0.84 - 0.132 * cohesion
            } else {
                0.84
            };
            let mut nearest = f32::INFINITY;
            let mut avoid = V::default();
            let mut local_velocity = V::default();
            let mut weight = 0.;
            for (j, b) in self.previous.iter().enumerate() {
                if i == j {
                    continue;
                }
                let delta = p - b.p;
                let d2 = delta.dot(delta);
                nearest = nearest.min(d2);
                if d2 < spacing * spacing {
                    let d = d2.sqrt().max(0.001);
                    avoid = avoid + delta * ((spacing - d) * 3.0 / d);
                }
                let w = (1. - d2 / 2.25).max(0.);
                if w > 0. {
                    local_velocity = local_velocity + self.velocities[j] * w;
                    weight += w;
                }
            }
            for other in others.clone() {
                let delta = p - other;
                let distance = delta.len();
                if distance < 0.90 {
                    avoid = avoid + delta.unit() * ((0.90 - distance) * 3.2);
                }
            }
            a.yield_to_angels(angels);
            a.decide(centre, nearest.sqrt(), &mut self.rng);
            let meal = a.meal.and_then(|id| food.grain(id));
            a.diving = p.1 < 0.78 || meal.is_some_and(|g| g.p.1 < 1.05);
            let (desired, pace) = if a.retreat > 0. {
                (
                    (a.flight + a.yielding + a.body.forward() * 0.55).unit(),
                    0.95,
                )
            } else if let Some(g) = meal {
                let distance = (g.p - p).len();
                let mut d = g.intercept(distance, 0.32) - p;
                // Reduce steering away from passing neighbours during
                // the final strike. Hard clearance still applies below.
                avoid = avoid * ((distance - 0.24) / 0.58).clamp(0.18, 1.);
                if g.settled && !g.held {
                    // Pitch down before reaching the bed, so the snout
                    // can touch the pellet while the belly clears the sand.
                    d.1 -= 0.085;
                }
                let pace = if a.recoil > 0. {
                    0.
                } else {
                    (d.len() * 1.55).clamp(0.29, 1.20)
                };
                (d.unit() * 2.7, pace)
            } else if p.1 < 0.76 {
                // Swim out of the feeding lane, even if a resting bout
                // began while this fish was occupied with a pellet.
                (a.body.forward() + V::UP * 2., 0.94)
            } else {
                match a.mode {
                    Activity::Shoal => {
                        let offset = centre - p;
                        // Close lateral gaps by steering. Along the run,
                        // let the leaders ease off and stragglers catch up.
                        let behind = offset.dot(axis) * order;
                        let across = offset - axis * behind;
                        let drift = local_velocity / weight.max(1.);
                        (
                            travel * 0.71
                                + offset * 0.32
                                + across * (0.60 * cohesion)
                                + drift * (0.66 + 2.20 * cohesion),
                            0.51 + (behind * 0.21).clamp(-0.16, 0.26),
                        )
                    }
                    Activity::Return => ((centre - p).unit() + travel * 0.26, 0.96),
                    Activity::Explore => {
                        let delta = a.goal - p;
                        (delta, (delta.len() * 0.9).clamp(0.035, 0.72))
                    }
                    Activity::Hover => {
                        let delta = a.goal - p;
                        (
                            delta + a.body.forward() * 0.15,
                            (delta.len() * 0.34).min(0.12),
                        )
                    }
                }
            };
            // Turn before the glass; the final clamp also covers a strong
            // avoidance impulse at the boundary.
            let ahead = p + a.body.forward() * 0.80;
            let mut wall = (open_water(ahead) - ahead) * 3.2;
            if meal.is_some() {
                wall.1 = 0.;
            }
            let attention = if let Some(g) = meal {
                Attention::Food(g.p)
            } else if a.retreat > 0. || a.mode == Activity::Hover {
                Attention::Rest
            } else if a.mode == Activity::Explore || a.search_floor > 0. {
                Attention::Explore
            } else {
                Attention::Cruise
            };
            a.gaze.step(a.body, a.scale, attention);
            a.swim(
                self.kind,
                desired + wall + a.skirt_rocks(rocks),
                pace,
                avoid,
            );
            a.aim = a.strike_target(self.kind, food);
            if let Some(g) = a.aim.and_then(|id| food.grain(id)) {
                a.approach_grain(self.kind, p, &g);
            }
        }
    }
}

// Limit how quickly a pair can close its remaining gap. Work on proposed
// displacements for this simulation tick, before either pose is rendered.
pub(super) fn closing_excess(gap: V, proposed_gap: V, radius: f32) -> V {
    let d2 = gap.dot(gap);
    if d2 > (radius + 0.95).powi(2) || d2 < 1e-10 {
        return V::default();
    }
    let d = d2.sqrt();
    let normal = gap / d;
    let closing = d - proposed_gap.dot(normal);
    let allowed = (d - radius) * (DT * 2.8);
    normal * (closing - allowed).max(0.)
}

fn share_clearance(a: &mut Agent, b: &mut Agent, start_a: V, start_b: V) {
    let correction = closing_excess(
        start_a - start_b,
        a.body.p - b.body.p,
        0.64 * (a.scale + b.scale),
    );
    // A passer-by can give a feeding fish a little more room.
    let share = match (a.meal.is_some(), b.meal.is_some()) {
        (true, false) => 0.30,
        (false, true) => 0.70,
        _ => 0.50,
    };
    a.body.p = tank_bounds(a.body.p + correction * share, a.diving);
    b.body.p = tank_bounds(b.body.p - correction * (1. - share), b.diving);
}

pub(crate) struct Tetras {
    groups: Vec<Group>,
    approaches: Vec<(f32, usize, usize)>,
}
impl Tetras {
    pub(super) fn new<'a>(
        schools: impl IntoIterator<Item = (Species, &'a [Fish])>,
        angels: &[Passage],
    ) -> Self {
        let mut school = Self {
            approaches: Vec::new(),
            groups: schools
                .into_iter()
                .map(|(kind, fish)| Group::new(kind, fish))
                .collect(),
        };
        // Reserve space before the first frame. A separate seed keeps
        // placement independent of each school's behavioural decisions.
        let mut rng = Rng::new(654781);
        let mut placed = Vec::new();
        for g in &mut school.groups {
            for a in &mut g.agents {
                let initial = a.body.p;
                let mut best = initial;
                let mut best_score = 0.;
                for attempt in 0..96 {
                    let p = if attempt == 0 {
                        initial
                    } else {
                        open_water(
                            initial
                                + V(
                                    rng.range(-1.65, 1.65),
                                    rng.range(-0.62, 0.62),
                                    rng.range(-1.25, 1.25),
                                ),
                        )
                    };
                    let room = angels
                        .iter()
                        .map(|b| (p - b.end).len() / (0.95 * (b.scale + a.scale)))
                        .chain(
                            placed
                                .iter()
                                .map(|&(q, s): &(V, f32)| (p - q).len() / (0.65 * (s + a.scale))),
                        )
                        .fold(f32::INFINITY, f32::min);
                    // Physical clearance takes priority. Among safe sites,
                    // prefer distinct side silhouettes at stocking time only.
                    let score = if room < 1. {
                        room
                    } else {
                        1. + placed
                            .iter()
                            .map(|&(q, s)| {
                                let dx = p.0 - q.0;
                                let dy = p.1 - q.1;
                                (dx * dx + 6.25 * dy * dy).sqrt() / (0.44 * (s + a.scale))
                            })
                            .fold(1., f32::min)
                    };
                    if score > best_score {
                        best = p;
                        best_score = score;
                    }
                    if score >= 2. {
                        break;
                    }
                }
                a.body.p = best;
                a.goal = best;
                placed.push((best, a.scale));
            }
        }
        school
    }
    pub fn movements(&self) -> impl Iterator<Item = (V, V)> + Clone + '_ {
        self.groups.iter().flat_map(|g| {
            g.agents
                .iter()
                .zip(&g.previous)
                .map(|(a, b)| (a.body.p, (a.body.p - b.p) / DT))
        })
    }
    pub fn contender(&self, grain: V, angel: V) -> Option<V> {
        self.groups
            .iter()
            .flat_map(|g| &g.agents)
            .filter(|a| a.meal.is_some() && (a.body.p - angel).len() < 2.0)
            .map(|a| a.body.p)
            .filter(|p| (*p - grain).len() < 1.55)
            .min_by(|a, b| (*a - grain).len().total_cmp(&(*b - grain).len()))
    }
    fn plan_meals(&mut self, angels: &[Passage], food: &mut Food) {
        // Let the best approaches across both schools line up first. Recheck
        // each choice after earlier swimmers have occupied their lanes.
        self.approaches.clear();
        for (school, g) in self.groups.iter_mut().enumerate() {
            g.snapshot();
            for (i, a) in g.agents.iter_mut().enumerate() {
                a.prepare_meal(angels);
                if let Some((_, cost)) = a.find_food(food) {
                    self.approaches.push((cost, school, i));
                } else if a.meal.is_some() {
                    // Still clear the previous pursuit and recoil.
                    self.approaches.push((f32::INFINITY, school, i));
                }
            }
        }
        self.approaches
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for &(_, school, i) in &self.approaches {
            let g = &mut self.groups[school];
            let a = &mut g.agents[i];
            let previous = a.meal;
            let meal = a.choose_food(g.kind, food);
            if previous != a.meal || meal.is_some_and(|g| g.held) {
                a.recoil = 0.;
            }
        }
    }

    pub fn step(&mut self, angels: &[Passage], food: &mut Food, rocks: &Relief) {
        self.plan_meals(angels, food);
        // All groups see the same start positions, even those that move last.
        for i in 0..self.groups.len() {
            let (before, rest) = self.groups.split_at_mut(i);
            let (group, after) = rest.split_first_mut().unwrap();
            let others = before
                .iter()
                .chain(after.iter())
                .flat_map(|g| g.previous.iter().map(|b| b.p));
            group.step(others, angels, food, rocks);
        }
        // Relaxation passes share the available room in a crowd. The
        // start positions stay fixed throughout, including across species.
        for _ in 0..3 {
            for g in &mut self.groups {
                for i in 1..g.agents.len() {
                    let (earlier, rest) = g.agents.split_at_mut(i);
                    for (j, b) in earlier.iter_mut().enumerate() {
                        share_clearance(&mut rest[0], b, g.previous[i].p, g.previous[j].p);
                    }
                }
            }
            // Each unordered pair once, in species order.
            for i in 1..self.groups.len() {
                let (before, rest) = self.groups.split_at_mut(i);
                let second = &mut rest[0];
                for first in before {
                    for (a, pa) in first.agents.iter_mut().zip(&first.previous) {
                        for (b, pb) in second.agents.iter_mut().zip(&second.previous) {
                            share_clearance(a, b, pa.p, pb.p);
                        }
                    }
                }
            }
            for g in &mut self.groups {
                for (a, start) in g.agents.iter_mut().zip(&g.previous) {
                    for large in angels {
                        let shift = closing_excess(
                            start.p - large.start,
                            a.body.p - large.end,
                            0.86 * (a.scale + large.scale),
                        );
                        a.body.p = tank_bounds(a.body.p + shift, a.diving);
                    }
                }
            }
        }
        for group in &mut self.groups {
            for (i, a) in group.agents.iter_mut().enumerate() {
                // At the sand/glass corner several neighbours can push a
                // forager in the same direction across all three passes.
                // Bound their combined shove, then recheck ground clearance.
                let start = group.previous[i].p;
                let mut displacement = a.body.p - start;
                if displacement.len() > DT * 1.60 {
                    a.body.p = tank_bounds(start + displacement.unit() * (DT * 1.60), a.diving);
                    displacement = a.body.p - start;
                }
                // Neighbours and a last lunge for food can override steering.
                // Keep the tangential part of the step, even at the glass.
                let room = a.rock_room();
                if let Some(gap) = rocks.offset(a.body.p, room) {
                    let slide = displacement + gap.unit() * (room - gap.len() + 0.001);
                    let next = tank_bounds(
                        start + slide * (DT * 1.60 / slide.len().max(DT * 1.60)),
                        a.diving,
                    );
                    a.body.p = if rocks.offset(next, room).is_none() {
                        next
                    } else {
                        start
                    };
                    displacement = a.body.p - start;
                }
                a.forward_speed = displacement.dot(a.body.forward()).max(0.) / DT;
                // Don't accelerate a sideways shove, a recoil or the
                // precisely aimed last reach for a flake. Respect clearance.
                let speed = displacement.len() / DT;
                if a.aim.is_some() || a.recoil > 0. || a.forward_speed < 0.9 * speed {
                    a.stroke.surge = 0.;
                } else {
                    a.stroke.surge = a.stroke.surge.min((1.60 / speed.max(0.01) - 1.).max(0.));
                }
                a.strike(group.kind, i, group.previous[i], food);
            }
        }
    }
    pub(super) fn sample(&self, time: f64, blend: f32, shoal: &super::Shoal, out: &mut [Pose]) {
        for g in &self.groups {
            for (i, (from, a)) in shoal.group(g.kind).zip(g.previous.iter().zip(&g.agents)) {
                let stroke = a.stroke_at(blend);
                out[i] = from.pose(a.body, blend, &shoal.fish[i], time, stroke);
                out[i].gaze = a.gaze.sample(g.kind, blend);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{aquarium::Aquarium, fish::Shoal, mesh::Mesh};

    #[test]
    fn the_morsel_reaches_the_open_lips_and_cannot_be_taken_through_the_cheek() {
        for kind in Species::ALL {
            let body = Body {
                p: V(0.8, 1., -0.4),
                pitch: -0.57,
                yaw_rate: 0.,
                pitch_rate: 0.,
                yaw: 1.25,
                speed: 0.,
                beat: 0.,
            };
            let scale = if kind == Species::Angel { 0.8 } else { 0.48 };
            let lips = kind.lips(body.p, body.yaw, body.pitch, scale, 0.);
            let mut grain = Grain::default();
            grain.p = lips - body.forward() * 0.04;
            assert!(!grain.reachable(body.mouth(kind, scale)));
            grain.p = lips + body.forward() * 0.09;
            assert!(grain.reachable(body.mouth(kind, scale)));

            let mut fish = Pose {
                center: [body.p.0, body.p.1, body.p.2, scale],
                attitude: [body.yaw, body.pitch, 0., 0.],
                ..Pose::default()
            };
            let mut morsel = Pose {
                center: [grain.p.0, grain.p.1, grain.p.2, 0.04],
                ..Pose::default()
            };
            let phase = if kind == Species::Angel { 0.8 } else { 0.92 };
            kind.feed_pose(&mut fish, phase);
            if kind != Species::Angel {
                let mut pellet = morsel;
                for t in [0.3, 0.76, 1., 1.3] {
                    kind.draw_chip(&fish, &mut pellet, t);
                    assert_eq!(pellet.center, morsel.center);
                }
                kind.draw_in(&fish, &mut pellet, 0.6);
                assert_eq!(pellet.center, morsel.center);
            }
            kind.draw_in(&fish, &mut morsel, phase);
            let [x, y, z, r] = morsel.center;
            let delta =
                V(x, y, z) - kind.lips(body.p, body.yaw, body.pitch, scale, fish.breathing[0]);
            assert!(delta.len() < r && delta.dot(body.forward()) > 0.);
            assert!(delta.cross(body.forward()).len() < 1e-5);
        }
    }

    fn floor_contest(distance: f32) -> (Agent, Food, V) {
        let fish = Fish::tetra(Species::Cardinal, &mut Rng::new(17));
        let mut a = Group::new(Species::Cardinal, &[fish]).agents.pop().unwrap();
        let p = V(0., bed(0., 0.), 0.);
        a.search_floor = 32.;
        a.body.yaw = 0.;
        a.body.pitch = 0.;
        a.body.p = p - V(0.49 * a.scale + distance, 0., 0.);
        let mut food = Food::default();
        assert!(food.drop_wafer(p));
        food.step(DT);
        food.grasp(0, p, 0.1).unwrap();
        (a, food, p)
    }

    #[test]
    fn a_cardinal_hits_a_sinking_grain_between_two_misses() {
        // #53, feeding-burst at 16.250–16.375 s on 29505fc. Replay the
        // corrected endpoints directly so earlier meals can change freely.
        let kind = Species::Cardinal;
        let fish = Fish::tetra(kind, &mut Rng::new(17));
        let mut a = Group::new(kind, &[fish]).agents.pop().unwrap();
        a.scale = 0.47192246;
        let from = Body {
            p: V(0.7276707, 3.4019313, 1.2999713),
            yaw: -6.5632567,
            pitch: -0.26604494,
            yaw_rate: 1.0960106,
            pitch_rate: 0.8823606,
            ..a.body
        };
        a.body = Body {
            p: V(0.7303461, 3.3544006, 1.2727627),
            yaw: -6.430976,
            pitch: -0.16316848,
            yaw_rate: 1.0204849,
            pitch_rate: 0.763663,
            ..from
        };
        let start = V(0.92635536, 3.3490481, 1.2370828);
        let end = V(0.9127828, 3.314342, 1.2367061);
        let mut food = Food::moving_grain(start, end, 0.036879145);
        let grain = food.claim(Eater::Tetra, 0);
        for (p, body) in [(start, from), (end, a.body)] {
            let mut g = grain;
            g.p = p;
            let mouth = body.mouth(kind, a.scale);
            assert!(g.lip_gap(mouth).len() > 0.62 * mouth.gape);
        }
        a.meal = Some(0);
        a.aim = Some(0);
        a.strike(kind, 9, from, &mut food);
        let (peck, phase) = food.peck_phases(0.40).next().unwrap();
        assert_eq!((peck.fish, peck.id), (9, 0));
        assert!(phase > 0.8 && phase < 1.);
        assert_eq!(food.grain(0).unwrap().p, end);
        assert!(a.recoil > 0.);
    }

    #[test]
    fn a_floor_searcher_can_snap_at_a_passing_flake_without_joining_a_crowd() {
        let kind = Species::Rummy;
        let fish = Fish::tetra(kind, &mut Rng::new(17));
        let mut a = Group::new(kind, &[fish]).agents.pop().unwrap();
        let mouth = a.body.mouth(kind, a.scale);
        let p = mouth.lips + mouth.forward * 0.036;
        let mut food = Food::moving_grain(p + V::UP * 0.04, p, 0.05);
        assert!(food.drop_wafer(p + V::UP * 0.35));
        food.claim(Eater::Tetra, 1);
        a.search_floor = 26.;
        assert!(a.find_food(&food).is_none());
        a.retreat = 0.5;
        assert_eq!(a.strike_target(kind, &food), None);
        a.retreat = 0.;
        a.aim = a.strike_target(kind, &food);
        assert_eq!(a.aim, Some(0));
        a.strike(kind, 0, a.body, &mut food);
        assert_eq!(a.meal, Some(0));
        assert_eq!(a.search_floor, 0.);
        assert_eq!(food.peck_phases(1.).count(), 1);
        assert!(food.strike(None, kind, 1, |_| mouth).is_none());
    }

    #[test]
    fn the_fish_facing_the_falling_flake_can_beat_a_closer_snout() {
        let kind = Species::Cardinal;
        let mut rng = Rng::new(17);
        let fish = [Fish::tetra(kind, &mut rng), Fish::tetra(kind, &mut rng)];
        let mut school = Tetras::new([(kind, &fish[..])], &[]);
        let p = V(0., 2., 1.);
        let mut food = Food::moving_grain(p + V::UP * 0.05, p, 0.04);
        for (a, offset) in school.groups[0].agents.iter_mut().zip([0.50, -0.82]) {
            a.body.yaw = 0.;
            a.body.p = p + V(offset - 0.48 * a.scale, 0., 0.);
        }
        school.plan_meals(&[], &mut food);
        let agents = &school.groups[0].agents;
        assert_eq!(agents[0].meal, None);
        assert_eq!(agents[1].meal, Some(0));
    }

    #[test]
    fn an_angel_chase_leaves_a_neighbouring_feeding_lane_open() {
        let kind = Species::Rummy;
        let fish = Fish::tetra(kind, &mut Rng::new(17));
        let mut a = Group::new(kind, &[fish]).agents.pop().unwrap();
        let rival = V(0., 2., 1.);
        let chase = Passage {
            start: rival - V(1.45, 0., 0.),
            end: rival - V(1.4, 0., 0.),
            scale: 0.9,
            threat: Some(rival),
        };
        a.body.p = rival + V::UP;
        a.prepare_meal(&[chase]);
        assert_eq!(a.retreat, 0.);
        a.body.p = rival;
        a.prepare_meal(&[chase]);
        assert!(a.retreat > 0. && a.search_floor > 0.);
    }

    #[test]
    fn the_nearer_school_gets_the_lane_then_yields_if_blocked() {
        let mut rng = Rng::new(17);
        let cardinal = [Fish::tetra(Species::Cardinal, &mut rng)];
        let rummy = [Fish::tetra(Species::Rummy, &mut rng)];
        let mut school = Tetras::new(
            [
                (Species::Cardinal, &cardinal[..]),
                (Species::Rummy, &rummy[..]),
            ],
            &[],
        );
        let mut food = Food::default();
        let p = V(0., bed(0., 1.), 1.);
        assert!(food.drop_wafer(p));
        assert!(food.drop_wafer(p + V(0.25, 0., 0.)));
        school.groups[0].agents[0].body.p = p + V(-1.3, 0.2, 0.);
        school.groups[1].agents[0].body.p = p + V(0.70, 0.2, 0.);
        // Hold both fish still to simulate a blocked approach. The other
        // school may take over without either pellet having been eaten.
        for tick in 0..24 {
            food.step(DT);
            school.plan_meals(&[], &mut food);
            let first = school.groups[0].agents[0].meal;
            let second = school.groups[1].agents[0].meal;
            if tick == 0 {
                assert_eq!(second, Some(1));
            }
            assert!(first.is_none() || second.is_none());
            if first.is_some() {
                assert!(school.groups[1].agents[0].disengage > 0.);
                assert_eq!(food.count, 2);
                return;
            }
        }
        panic!("stalled fish kept blocking the lane");
    }

    #[test]
    fn one_failed_nip_leaves_the_grain_with_the_shrimp() {
        let (mut a, mut food, p) = floor_contest(0.);
        assert!(a.choose_food(Species::Cardinal, &mut food).unwrap().held);
        assert_eq!(
            food.bite(
                0,
                Species::Cardinal,
                0,
                a.body.mouth(Species::Cardinal, a.scale)
            ),
            Bite::Miss
        );
        food.step(DT);
        assert!(a.choose_food(Species::Cardinal, &mut food).is_none());
        assert_eq!(a.mode, Activity::Return);
        food.step(DT);
        assert!(food.target(Eater::Tetra, p, 1., None, |_| true).is_none());

        let q = V(0.8, bed(0.8, 0.), 0.);
        assert!(food.drop_wafer(q));
        food.step(DT);
        let grain = a.choose_food(Species::Cardinal, &mut food).unwrap();
        assert!(!grain.held);
        assert_eq!(a.meal, Some(1));
        let mut mouth = a.body.mouth(Species::Cardinal, a.scale);
        mouth.lips = grain.p - mouth.forward * 0.036;
        mouth.centre = q;
        assert_eq!(food.bite(1, Species::Cardinal, 0, mouth), Bite::Peck);
        food.finish_meal(0);
        assert_eq!(food.count, 1);

        // A new grain in the same slot is fair game.
        food.step(DT);
        assert!(food.drop_wafer(p));
        food.step(DT);
        food.grasp(0, p, 0.1).unwrap();
        assert!(a.choose_food(Species::Cardinal, &mut food).unwrap().held);
    }

    #[test]
    fn even_a_bold_tetra_stops_chasing_an_unreachable_grain() {
        let duration = |boldness| {
            let (mut a, mut food, _) = floor_contest(1.);
            a.boldness = boldness;
            let mut ticks = 0;
            for tick in 0..80 {
                food.step(DT);
                if a.choose_food(Species::Cardinal, &mut food).is_some() {
                    assert_eq!(ticks, tick, "resumed a failed pursuit");
                    ticks += 1;
                }
            }
            assert_eq!(a.mode, Activity::Return);
            ticks as f32 * DT
        };
        let timid = duration(0.);
        let bold = duration(1.);
        assert!(0. < timid && timid < bold && bold < 3.);
    }

    #[test]
    fn a_kick_is_followed_by_a_quiet_glide_and_fins_open_when_braking() {
        let longest_glide = |kind| {
            let fish = Fish::tetra(kind, &mut Rng::new(17));
            let mut group = Group::new(kind, &[fish]);
            let a = &mut group.agents[0];
            let mut kicks = 0;
            let mut glide = 0;
            let mut longest = 0;
            for _ in 0..80 {
                let before = a.body.speed;
                a.propulsion(kind, 0.55);
                if a.body.speed > before && a.effort > 0.70 {
                    kicks += 1;
                }
                if a.body.speed < before && a.body.speed > 0.30 && a.effort < 0.25 {
                    glide += 1;
                    longest = longest.max(glide);
                } else {
                    glide = 0;
                }
            }
            assert!(kicks > 2 && longest > 0);
            let before = a.body.speed;
            a.propulsion(kind, 0.);
            assert!(a.stroke.brake > 0.5 && a.body.speed < before - DT);
            longest
        };
        assert!(longest_glide(Species::Rummy) > longest_glide(Species::Cardinal));
    }

    #[test]
    fn rapid_tail_cycles_reach_the_display_between_simulation_ticks() {
        let mut tank = Aquarium::without_obstacles();
        let mut previous = tank.poses(0.);
        let mut now = previous.clone();
        let mut fast = [0; 2];
        let mut gliding = [0; 2];
        for frame in 1..=60 * 12 {
            tank.update(frame as f64 / 60., &mut now);
            for (n, kind) in [Species::Cardinal, Species::Rummy].into_iter().enumerate() {
                for i in tank.group(kind) {
                    let [_, _, phase, swing] = now[i].attitude;
                    let hz = shortest(phase - previous[i].attitude[2]) * 60. / TAU;
                    assert!((5.0..11.).contains(&hz), "fish {i} frame {frame}: {hz} Hz");
                    assert!((0.0..=0.70).contains(&swing));
                    if hz > 8. && swing > 0.4 {
                        fast[n] += 1;
                    }
                    if swing < 0.02 {
                        gliding[n] += 1;
                    }
                }
            }
            std::mem::swap(&mut previous, &mut now);
        }
        assert!(fast.into_iter().all(|count| count > 60));
        assert!(gliding.into_iter().all(|count| count > 60));
    }

    #[test]
    fn a_dart_loads_the_tail_and_advances_once_without_overshoot() {
        for kind in [Species::Cardinal, Species::Rummy] {
            let fish = Fish::tetra(kind, &mut Rng::new(17));
            let mut a = Group::new(kind, &[fish]).agents.pop().unwrap();
            a.swim(kind, a.body.forward(), 0.75, V::default());
            let stroke = a.stroke_at(0.5);
            assert!(stroke.amplitude > 0.4);
            assert!(stroke.travel(0.625) - stroke.travel(0.375) > 0.33);
            assert_eq!(stroke.travel(0.), 0.);
            assert_eq!(stroke.travel(1.), 1.);
            let mut last = 0.;
            for i in 1..=64 {
                let next = stroke.travel(i as f32 / 64.);
                assert!(next > last && next <= 1.);
                last = next;
            }
            a.swim(kind, a.body.forward(), 0.75, V::default());
            assert_eq!(a.stroke.surge, 0.);
            assert!(a.stroke.amplitude > 0.4);
            a.swim(kind, a.body.forward(), 0.1, V::default());
            assert!(a.stroke_at(0.95).amplitude < 0.02);
        }
    }

    #[test]
    fn angular_velocity_stays_continuous_across_ticks_even_when_feeding() {
        // Sample the actual display pose on each side of the tick. A
        // linear interpolation of angles would jump here even if the
        // simulation put a bound on acceleration.
        let mut tank = Aquarium::without_obstacles();
        let mut before = tank.poses(0.);
        let mut at = before.clone();
        let mut after = before.clone();
        let epsilon = crate::aquarium::DT as f64 / 64.;
        for tick in 1..=8 * 40 {
            if tick == 64 || tick == 192 {
                tank.feed(tick as f64 / crate::aquarium::RATE);
            }
            let t = tick as f64 / crate::aquarium::RATE;
            tank.update(t - epsilon, &mut before);
            tank.update(t, &mut at);
            tank.update(t + epsilon, &mut after);
            for (id, pose) in at.iter().enumerate() {
                for axis in 0..2 {
                    let left = shortest(pose.attitude[axis] - before[id].attitude[axis]);
                    let right = shortest(after[id].attitude[axis] - pose.attitude[axis]);
                    let jump = (right - left).abs() / epsilon as f32;
                    assert!(jump < 0.025, "fish {id} axis {axis} at {t}s: {jump} rad/s");
                }
            }
        }
    }

    #[test]
    fn stationary_tetras_ignore_steep_goals_until_they_make_headway() {
        for kind in [Species::Cardinal, Species::Rummy] {
            let fish = Fish::tetra(kind, &mut Rng::new(17));
            let mut a = Group::new(kind, &[fish]).agents.pop().unwrap();
            // The tail may still be pushing when a neighbour blocks travel.
            for i in 0..16 {
                a.forward_speed = 0.;
                let vertical = if i % 4 < 2 { 1. } else { -1. };
                a.swim(kind, V(0.1, vertical, 0.), 0.55, V::default());
                assert!(a.body.pitch.abs() < 0.04);
            }
            for _ in 0..8 {
                a.forward_speed = a.body.speed;
                a.swim(kind, V(0.1, 1., 0.), 0.65, V::default());
            }
            assert!(a.body.pitch > 0.25);
        }
    }

    #[test]
    fn turns_ease_in_and_do_not_lock_at_a_constant_rate() {
        let shoal = Shoal::new(&mut Mesh::default());
        let (mut angels, mut tetras) = shoal.swimmers();
        let mut food = Food::default();
        // Check two-second windows at any fast turning rate, not just the cap.
        let mut rates = vec![[0_f32; 16]; shoal.group(Species::Angel).start];
        for tick in 0..120 * 8 {
            angels.step(&mut food, |_, _| None);
            tetras.step(&angels.passages(), &mut food, &Relief::default());
            for g in &tetras.groups {
                for (id, (a, prev)) in shoal.group(g.kind).zip(g.agents.iter().zip(&g.previous)) {
                    let history = &mut rates[id];
                    let rate = shortest(a.body.yaw - prev.yaw) / DT;
                    assert!((rate - history[(tick + 15) % 16]).abs() < 1.);
                    history[tick % 16] = rate;
                    let min = history.iter().copied().fold(f32::INFINITY, f32::min);
                    let max = history.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    assert!(
                        (min < 1. && max > -1.) || max - min > 0.10,
                        "fish {id} at tick {tick}: {history:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_third_school_shares_clearance_with_each_earlier_school() {
        let mut rng = Rng::new(17);
        let fish = [Fish::tetra(Species::Cardinal, &mut rng)];
        for neighbour in [0, 1] {
            let mut tetras = Tetras::new([(Species::Cardinal, &fish[..]); 3], &[]);
            let start = V(0., 2., 1.);
            tetras.groups[1 - neighbour].agents[0].body.p = V(3., 2., 1.);
            tetras.groups[neighbour].agents[0].body.p = start;
            tetras.groups[2].agents[0].body.p = start + V(0.1, 0., 0.);
            tetras.step(&[], &mut Food::default(), &Relief::default());
            let a = &tetras.groups[neighbour];
            let b = &tetras.groups[2];
            assert_eq!(a.previous[0].p, start);
            let gap = b.agents[0].body.p - a.agents[0].body.p;
            let allowed = (0.64 * 2. * fish[0].scale - 0.1) * (DT * 2.8);
            assert!(gap.0 >= 0.1 + allowed - 1e-6);
        }
    }

    #[test]
    fn schools_alternate_between_close_runs_and_looser_turns() {
        let (mut angels, mut tetras) = Shoal::new(&mut Mesh::default()).swimmers();
        let mut food = Food::default();
        let mut runs = vec![0; tetras.groups.len()];
        let mut turns = runs.clone();
        // Include scouts and resting fish. A shared heading alone could
        // also describe fish travelling independently across the tank.
        for _ in 0..360 {
            for _ in 0..4 {
                angels.step(&mut food, |g, a| tetras.contender(g, a));
                tetras.step(&angels.passages(), &mut food, &Relief::default());
            }
            for (k, group) in tetras.groups.iter().enumerate() {
                let fish = &group.agents;
                let mut heading = V::default();
                let mut close = 0;
                for (i, a) in fish.iter().enumerate() {
                    heading = heading + a.body.forward();
                    if fish
                        .iter()
                        .enumerate()
                        .any(|(j, b)| i != j && (a.body.p - b.body.p).len() < 0.8)
                    {
                        close += 1;
                    }
                }
                let agreement = heading.len() / fish.len() as f32;
                runs[k] += usize::from(agreement > 0.7 && close * 4 >= fish.len() * 3);
                turns[k] += usize::from(agreement < 0.45);
            }
        }
        for (i, group) in tetras.groups.iter().enumerate() {
            if group.agents.len() >= 10 {
                assert!(
                    runs[i] > 30 && turns[i] > 10,
                    "{:?}: {} runs, {} turns",
                    group.kind,
                    runs[i],
                    turns[i]
                );
            }
        }
    }

    #[test]
    fn individuals_leave_hold_position_and_rejoin_in_each_species() {
        let shoal = Shoal::new(&mut Mesh::default());
        for index in 0..Species::ALL.len() - 1 {
            let (mut angels, mut tetras) = shoal.swimmers();
            let mut food = Food::default();
            let group = &tetras.groups[index];
            let mut explored = vec![false; group.agents.len()];
            let mut rested = explored.clone();
            let mut rejoined = explored.clone();
            let mut mixed_ticks = 0;
            for _ in 0..1440 {
                let group = &tetras.groups[index];
                let old_modes: Vec<_> = group.agents.iter().map(|a| a.mode).collect();
                angels.step(&mut food, |g, a| tetras.contender(g, a));
                tetras.step(&angels.passages(), &mut food, &Relief::default());
                let group = &tetras.groups[index];
                let mut moving_group = V::default();
                let mut count = 0;
                for a in &group.agents {
                    if a.mode == Activity::Shoal {
                        moving_group = moving_group + a.body.p;
                        count += 1;
                    }
                }
                if count == 0 {
                    continue;
                }
                let centre = moving_group / count as f32;
                let mut exploring = false;
                let mut hovering = false;
                for (i, a) in group.agents.iter().enumerate() {
                    if a.mode == Activity::Explore && (a.body.p - centre).len() > 1.6 {
                        explored[i] = true;
                        exploring = true;
                    }
                    if a.mode == Activity::Hover && a.body.speed < 0.12 {
                        rested[i] = true;
                        hovering = true;
                    }
                    if old_modes[i] == Activity::Return && a.mode == Activity::Shoal {
                        rejoined[i] = true;
                    }
                }
                mixed_ticks += usize::from(exploring && hovering && count >= 3);
            }
            let completed = (0..explored.len())
                .filter(|&i| explored[i] && rested[i] && rejoined[i])
                .count();
            assert!(
                completed * 4 >= explored.len() * 3,
                "{completed} of {}",
                explored.len()
            );
            assert!(mixed_ticks > 80, "{mixed_ticks} mixed ticks");
        }
    }

    #[test]
    fn tetras_pass_large_fish_with_clearance_without_jolting_either_fish() {
        let mut aquarium = Aquarium::without_obstacles();
        let split = aquarium.group(Species::Angel).start;
        let mut poses = aquarium.poses(0.);
        let centre = |p: &Pose| V(p.center[0], p.center[1], p.center[2]);
        let mut previous: Vec<_> = poses.iter().map(centre).collect();
        let mut passed_nearby = vec![false; poses.len() - split];
        for frame in 1..=300 * 32 {
            aquarium.update(frame as f64 / 32., &mut poses);
            for (i, p) in poses.iter().enumerate() {
                let position = centre(p);
                let speed = (position - previous[i]).len() * 32.;
                assert!(
                    speed < if i < split { 1.65 } else { 0.55 },
                    "fish {i} speed {speed}"
                );
                previous[i] = position;
            }
            for (i, angel) in poses[split..].iter().enumerate() {
                for tetra in &poses[..split] {
                    let distance = (centre(angel) - centre(tetra)).len();
                    let scale = angel.center[3] + tetra.center[3];
                    assert!(
                        distance > 0.65 * scale,
                        "close pass at frame {frame}: {distance}"
                    );
                    passed_nearby[i] |= distance < 1.25 * scale;
                }
            }
        }
        assert!(passed_nearby.into_iter().all(|near| near));
    }

    #[test]
    fn playback_matches_after_pausing_skipping_and_rewinding() {
        let mut aquarium = Aquarium::without_obstacles();
        let first = aquarium.poses(36.6875);
        for frame in 0..=1174 {
            aquarium.poses(frame as f64 / 32.);
        }
        for second in [36.6875, 36.6875, 48., 36.6875] {
            let replay = aquarium.poses(second);
            if second == 36.6875 {
                for (a, b) in first.iter().zip(replay) {
                    assert_eq!(a.center, b.center);
                    assert_eq!(a.attitude, b.attitude);
                    assert_eq!(a.breathing, b.breathing);
                }
            }
        }
    }
}
