//! A grain remains in the same slot from the surface to the sand or a mouth.
use crate::{
    habitat::bed,
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
};

pub const SLOTS: usize = 30;
const PINCH: usize = 12;
#[derive(Clone, Copy, Default)]
pub struct Grain {
    pub p: V,
    before: V,
    sink: f32,
    phase: f32,
    radius: f32,
    pub settled: bool,
    claims: u8,
    pub held: bool,
    challenged: bool,
    concealed: bool,
}

impl Grain {
    pub fn in_reach(&self, mouth: V, reach: f32) -> bool {
        (self.p - mouth).len() <= reach + self.radius
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Eater {
    Angel = 1,
    Tetra = 2,
    Shrimp = 4,
}

pub struct Food {
    grains: [Option<Grain>; SLOTS],
    rng: Rng,
    pub count: usize,
    // Successful bites in the latest step, in simulation order.
    pub bites: Vec<(crate::fish::Species, usize, usize)>,
    #[cfg(test)]
    pub eaten: [usize; 4],
}
impl Default for Food {
    fn default() -> Self {
        Self {
            grains: [None; SLOTS],
            rng: Rng::new(81377),
            count: 0,
            bites: Vec::new(),
            #[cfg(test)]
            eaten: [0; 4],
        }
    }
}
impl Food {
    pub fn scatter(&mut self) -> usize {
        let x = self.rng.range(-0.35, 0.62);
        let mut added = 0;
        for slot in self.grains.iter_mut().filter(|g| g.is_none()).take(PINCH) {
            let p = V(
                x + self.rng.range(-1.00, 1.00),
                self.rng.range(5.03, 5.12),
                self.rng.range(0.48, 1.55),
            );
            *slot = Some(Grain {
                p,
                before: p,
                sink: self.rng.range(0.18, 0.58),
                phase: self.rng.range(0., std::f32::consts::TAU),
                radius: self.rng.range(0.029, 0.055),
                settled: false,
                claims: 0,
                held: false,
                challenged: false,
                concealed: false,
            });
            added += 1;
        }
        self.count += added;
        added
    }
    // A sinking wafer released just above the sand for close observation.
    pub fn drop_wafer(&mut self, at: V) -> bool {
        let Some(slot) = self.grains.iter_mut().find(|g| g.is_none()) else {
            return false;
        };
        *slot = Some(Grain {
            p: at,
            before: at,
            radius: 0.051,
            sink: 0.46,
            phase: 1.5,
            ..Grain::default()
        });
        self.count += 1;
        true
    }
    pub fn grasp(&mut self, id: usize, claws: V, reach: f32) -> Option<f32> {
        let grain = self.grains[id].as_mut()?;
        if grain.held || !grain.settled || !grain.in_reach(claws, reach) {
            return None;
        }
        grain.held = true;
        Some(grain.radius)
    }
    pub fn handle(&mut self, id: usize, position: V, radius: f32, concealed: bool) {
        let grain = self.grains[id]
            .as_mut()
            .expect("a held grain stays in its slot");
        grain.p = position;
        grain.radius = radius;
        grain.concealed = concealed;
    }
    pub fn finish_meal(&mut self, id: usize) {
        debug_assert!(self.grains[id].is_some_and(|g| g.held));
        self.grains[id] = None;
        self.count -= 1;
        #[cfg(test)]
        {
            self.eaten[3] += 1;
        }
    }
    pub fn step(&mut self, dt: f32) {
        for g in self.grains.iter_mut().flatten() {
            g.claims = 0;
            g.before = g.p;
            if !g.settled {
                g.phase += dt * (1.7 + g.sink);
                g.p = g.p + V(g.phase.sin() * 0.12, -g.sink, (g.phase * 0.8).cos() * 0.08) * dt;
                let floor = bed(g.p.0, g.p.2) + g.radius * 0.6;
                if g.p.1 <= floor {
                    g.p.1 = floor;
                    g.settled = true;
                }
            }
        }
    }
    // Limit the crowd aiming at any one grain, while different species may
    // still contest it. Keep following a visible target across ticks.
    pub fn target(
        &mut self,
        who: Eater,
        origin: V,
        range: f32,
        previous: Option<usize>,
        accepts: impl Fn(&Grain) -> bool,
    ) -> Option<(usize, Grain)> {
        if self.count == 0 {
            return None;
        }
        let mut best = None;
        let mut score = range * range;
        for (id, slot) in self.grains.iter().enumerate() {
            let Some(g) = slot else { continue };
            if g.concealed || g.claims & who as u8 != 0 || !accepts(g) {
                continue;
            }
            // One continuous challenge per held grain. Only the previous
            // claimant can continue it, even after this tick's claims reset.
            if who == Eater::Tetra && g.challenged && previous != Some(id) {
                continue;
            }
            let gap = g.p - origin;
            let d = gap.dot(gap) * if previous == Some(id) { 0.60 } else { 1. };
            if d < score {
                score = d;
                best = Some((id, *g));
            }
        }
        if let Some((id, _)) = best {
            let grain = self.grains[id].as_mut().unwrap();
            grain.claims |= who as u8;
            if who == Eater::Tetra && grain.held {
                grain.challenged = true;
            }
        }
        best
    }
    pub fn bite(&mut self, id: usize, mouth: V, reach: f32, who: Eater) -> bool {
        let Some(g) = self.grains[id] else {
            return false;
        };
        if g.held || g.claims & who as u8 == 0 || !g.in_reach(mouth, reach) {
            return false;
        }
        self.grains[id] = None;
        self.count -= 1;
        #[cfg(test)]
        {
            self.eaten[match who {
                Eater::Angel => 0,
                Eater::Tetra if !g.settled => 1,
                Eater::Tetra => 2,
                Eater::Shrimp => 3,
            }] += 1;
        }
        true
    }
    pub fn sample(&self, blend: f32, poses: &mut [Pose]) {
        for (out, g) in poses.iter_mut().zip(&self.grains) {
            *out = if let Some(g) = g {
                let p = g.before.lerp(g.p, blend);
                Pose {
                    center: [p.0, p.1, p.2, g.radius],
                    attitude: [g.phase, 0.28 * g.phase.sin(), 0., 0.],
                    ..Pose::default()
                }
            } else {
                Pose::default()
            };
        }
    }
}
pub fn build(mesh: &mut Mesh, first: usize) {
    for i in 0..SLOTS {
        mesh.ellipsoid(
            V::default(),
            V(1., 0.58, 0.76),
            Skin {
                mat: 20,
                animal: (first + i) as i16,
                tint: V(1., 0.87 + (i % 4) as f32 * 0.05, 0.9),
            },
            10,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aquarium::Aquarium;

    #[test]
    fn refilling_only_uses_empty_slots_and_one_grain_can_be_eaten_once() {
        let mut food = Food::default();
        assert_eq!(food.scatter(), 12);
        let first = food.grains[0].unwrap().p;
        assert_eq!(food.scatter(), 12);
        assert_eq!(food.scatter(), 6);
        assert_eq!(food.scatter(), 0);
        assert_eq!((first - food.grains[0].unwrap().p).len(), 0.);
        let (id, grain) = food
            .target(Eater::Tetra, first, 1., None, |_| true)
            .unwrap();
        assert!(!food.bite(id, first + V::UP, 0.1, Eater::Tetra));
        assert!(food.bite(id, grain.p, 0.1, Eater::Tetra));
        assert!(!food.bite(id, grain.p, 0.1, Eater::Angel));
        assert_eq!(food.scatter(), 1);
    }

    #[test]
    fn meals_are_contested_in_midwater_and_cleaned_from_the_sand() {
        let mut aquarium = Aquarium::without_obstacles();
        let mut poses = aquarium.poses(0.);
        let mut last = poses.clone();
        let angels = aquarium.group(crate::fish::Species::Angel);
        let pos = |p: &Pose| V(p.center[0], p.center[1], p.center[2]);
        let mut total = 0;
        for tick in 0..1200 {
            if [0, 400, 800].contains(&tick) {
                total += aquarium.feed();
            }
            aquarium.update(tick as f64 / 8., &mut poses);
            for (i, p) in poses.iter().enumerate() {
                let speed = (pos(p) - pos(&last[i])).len() * 8.;
                assert!(
                    speed < 1.8,
                    "fish {i} jumped at feeding tick {tick}: {speed}"
                );
                if i < angels.start {
                    for large in &poses[angels.clone()] {
                        assert!(
                            (pos(large) - pos(p)).len() > 0.60 * (large.center[3] + p.center[3])
                        );
                    }
                }
            }
            last.copy_from_slice(&poses);
            assert_eq!(
                aquarium.food().count + aquarium.food().eaten.iter().sum::<usize>(),
                total
            );
        }
        assert!(
            aquarium.food().eaten.iter().all(|&n| n > 0),
            "{:?}",
            aquarium.food().eaten
        );
        assert_eq!(aquarium.food().count, 0);
    }
}
