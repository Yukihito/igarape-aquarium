//! Tetras advance on a fixed simulation clock. Rendering interpolates between
//! ticks, so observing an individual or redrawing a paused window costs no decisions.
use super::{Fish, Pose, Species};
use crate::math::{Rng, V};

const RATE: f64 = 8.;
const DT: f32 = 1. / RATE as f32;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Activity {
    Shoal,
    Explore,
    Hover,
    Return,
}

#[derive(Clone, Copy)]
struct Body {
    p: V,
    yaw: f32,
    pitch: f32,
    speed: f32,
    beat: f32,
}
impl Body {
    fn forward(self) -> V {
        let (s, c) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        V(c * flat, up, s * flat)
    }
}

fn shortest(angle: f32) -> f32 {
    angle.sin().atan2(angle.cos())
}
fn open_water(p: V) -> V {
    // Keep inspection points in the open channel in front of the driftwood.
    V(
        p.0.clamp(-4.25, 4.25),
        p.1.clamp(1.05, 3.65),
        p.2.clamp(0.25, 2.75),
    )
}

struct Agent {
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
}

impl Agent {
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

    fn swim(&mut self, desired: V, pace: f32, repulsion: V) {
        let b = &mut self.body;
        let direction = desired + repulsion;
        let turn = if direction.len() > 0.035 {
            shortest(direction.2.atan2(direction.0) - b.yaw)
        } else {
            0.
        };
        let turn_rate = if self.mode == Activity::Hover {
            0.62
        } else {
            2.05
        };
        b.yaw += turn.clamp(-turn_rate * DT, turn_rate * DT);
        let pitch = direction
            .1
            .atan2(direction.0.hypot(direction.2))
            .clamp(-0.52, 0.52);
        b.pitch += (pitch - b.pitch).clamp(-0.84 * DT, 0.84 * DT);
        let speed = (pace * self.thrust + 0.25 * repulsion.len()).min(1.45)
            * (1. - 0.65 * (turn.abs() / 2.).min(1.));
        b.speed += (speed - b.speed).clamp(-1.35 * DT, 0.98 * DT);
        b.p = open_water(b.p + b.forward() * (DT * b.speed));
        b.beat += DT * (2.4 + 8.8 * b.speed);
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
        let mut rng = Rng::new(if cardinal { 83419 } else { 319731 });
        let level = if cardinal { 1.85 } else { 2.65 };
        let depth = if cardinal { 1.65 } else { 0.85 };
        let mut agents = Vec::with_capacity(fish.len());
        for (i, f) in fish.iter().enumerate() {
            let x = (i as f32 / fish.len() as f32 - 0.5) * 3.15 + rng.range(-0.18, 0.18);
            let p = open_water(V(
                x + f.offset.0 + if cardinal { -0.5 } else { 0.8 },
                level + f.offset.1,
                depth + f.offset.2,
            ));
            let body = Body {
                p,
                yaw: if cardinal { 0.1 } else { 3.0 },
                pitch: 0.,
                speed: 0.34,
                beat: f.phase,
            };
            agents.push(Agent {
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

    fn step(&mut self) {
        let mut centre = V::default();
        let mut members = 0;
        for (i, a) in self.agents.iter().enumerate() {
            self.previous[i] = a.body;
            self.velocities[i] = a.body.forward() * a.body.speed;
            if a.mode == Activity::Shoal {
                centre = centre + a.body.p;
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
        for (i, a) in self.agents.iter_mut().enumerate() {
            let p = a.body.p;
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
                if d2 < 0.76 * 0.76 {
                    let d = d2.sqrt().max(0.001);
                    avoid = avoid + delta * ((0.76 - d) * 2.8 / d);
                }
                let w = (1. - d2 / 2.25).max(0.);
                if w > 0. {
                    local_velocity = local_velocity + self.velocities[j] * w;
                    weight += w;
                }
            }
            a.decide(centre, nearest.sqrt(), &mut self.rng);
            let (desired, pace) = match a.mode {
                Activity::Shoal => (
                    travel * 0.62 + (centre - p) * 0.46 + local_velocity * (0.58 / weight.max(1.)),
                    0.51,
                ),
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
            };
            // Turn before the glass; the final clamp also covers a strong
            // avoidance impulse at the boundary.
            let ahead = p + a.body.forward() * 0.80;
            let wall = (open_water(ahead) - ahead) * 3.2;
            a.swim(desired + wall, pace, avoid);
        }
    }
}

pub(super) struct Tetras {
    groups: [Group; 2],
    tick: u64,
}
impl Tetras {
    pub fn new(cardinals: &[Fish], rummies: &[Fish]) -> Self {
        Self {
            groups: [
                Group::new(Species::Cardinal, cardinals),
                Group::new(Species::Rummy, rummies),
            ],
            tick: 0,
        }
    }
    pub fn sample(&mut self, time: f64, fish: &[Fish], out: &mut [Pose]) {
        let clock = time * RATE;
        let target = clock.floor() as u64 + 1;
        if target < self.tick {
            let split = self.groups[0].agents.len();
            *self = Self::new(&fish[..split], &fish[split..]);
        }
        while self.tick < target {
            for group in &mut self.groups {
                group.step();
            }
            self.tick += 1;
        }
        let blend = clock.fract() as f32;
        let mut output = out.iter_mut().zip(fish);
        for g in &self.groups {
            for (from, a) in g.previous.iter().zip(&g.agents) {
                let (pose, f) = output.next().unwrap();
                let to = a.body;
                let p = from.p.lerp(to.p, blend);
                let speed = from.speed + (to.speed - from.speed) * blend;
                *pose = Pose {
                    center: [p.0, p.1, p.2, f.scale],
                    attitude: [
                        from.yaw + shortest(to.yaw - from.yaw) * blend,
                        from.pitch + (to.pitch - from.pitch) * blend,
                        from.beat + (to.beat - from.beat) * blend,
                        (0.14 + speed * 1.08).min(1.2),
                    ],
                    breathing: f.breathing(time as f32),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fish::Shoal, mesh::Mesh};

    #[test]
    fn individuals_leave_hold_position_and_rejoin_in_each_species() {
        let mut shoal = Shoal::new(&mut Mesh::default());
        for group in &mut shoal.tetras.groups {
            let mut explored = vec![false; group.agents.len()];
            let mut rested = explored.clone();
            let mut rejoined = explored.clone();
            let mut mixed_ticks = 0;
            for _ in 0..1440 {
                let old_modes: Vec<_> = group.agents.iter().map(|a| a.mode).collect();
                group.step();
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
    fn playback_matches_after_pausing_skipping_and_rewinding() {
        let mut shoal = Shoal::new(&mut Mesh::default());
        let first = shoal.poses(36.6875);
        for frame in 0..=1174 {
            shoal.poses(frame as f64 / 32.);
        }
        for second in [36.6875, 36.6875, 48., 36.6875] {
            let replay = shoal.poses(second);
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
