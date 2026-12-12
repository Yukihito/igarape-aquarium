//! A grain remains in the same slot from the surface to the sand or a mouth.
use crate::{
    fish::Species,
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
    pub fn in_front_of(&self, lips: V, forward: V) -> bool {
        (self.p - lips).dot(forward) >= -0.5 * self.radius
    }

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

// Consumed in the simulation, but still on screen until the step ends.
// Reserve the slot so a paused refill cannot overwrite its final approach.
struct Finishing {
    id: usize,
    grain: Grain,
    fish: Option<(Species, usize)>,
}

pub struct Food {
    grains: [Option<Grain>; SLOTS],
    rng: Rng,
    pub count: usize,
    finishing: Vec<Finishing>,
    // Completed bites at the displayed tick, in simulation order.
    pub bites: Vec<(Species, usize, usize)>,
    #[cfg(test)]
    pub eaten: [usize; 4],
}
impl Default for Food {
    fn default() -> Self {
        Self {
            grains: [None; SLOTS],
            rng: Rng::new(81377),
            count: 0,
            finishing: Vec::new(),
            bites: Vec::new(),
            #[cfg(test)]
            eaten: [0; 4],
        }
    }
}
impl Food {
    pub fn visible_count(&self) -> usize {
        self.count + self.finishing.len()
    }

    fn vacancies(&self) -> impl Iterator<Item = usize> + use<> {
        // Snapshot the free slots before mutating the grains or RNG.
        let mut free = self.grains.each_ref().map(Option::is_none);
        for f in &self.finishing {
            free[f.id] = false;
        }
        (0..SLOTS).filter(move |&i| free[i])
    }

    pub fn scatter(&mut self) -> usize {
        let x = self.rng.range(-0.35, 0.62);
        let mut added = 0;
        for id in self.vacancies().take(PINCH) {
            let p = V(
                x + self.rng.range(-1.00, 1.00),
                self.rng.range(5.03, 5.12),
                self.rng.range(0.48, 1.55),
            );
            self.grains[id] = Some(Grain {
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
        let Some(id) = self.vacancies().next() else {
            return false;
        };
        self.grains[id] = Some(Grain {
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
        self.consume(id, None);
        #[cfg(test)]
        {
            self.eaten[3] += 1;
        }
    }
    fn consume(&mut self, id: usize, fish: Option<(Species, usize)>) {
        let grain = self.grains[id]
            .take()
            .expect("a meal consumes a live grain");
        self.finishing.push(Finishing { id, grain, fish });
        self.count -= 1;
    }

    pub fn pending_bites(&self) -> impl Iterator<Item = (Species, usize, usize)> + '_ {
        self.finishing
            .iter()
            .filter_map(|f| f.fish.map(|(kind, i)| (kind, i, f.id)))
    }

    #[cfg(test)]
    pub fn step(&mut self, dt: f32) {
        self.step_on(dt, |p| crate::habitat::bed(p.0, p.2));
    }
    pub fn step_on(&mut self, dt: f32, height: impl Fn(V) -> f32) {
        self.bites.clear();
        for f in self.finishing.drain(..) {
            if let Some((kind, i)) = f.fish {
                self.bites.push((kind, i, f.id));
            }
        }
        if self.count == 0 {
            return;
        }
        for g in self.grains.iter_mut().flatten() {
            g.claims = 0;
            g.before = g.p;
            if !g.settled {
                g.phase += dt * (1.7 + g.sink);
                g.p = g.p + V(g.phase.sin() * 0.12, -g.sink, (g.phase * 0.8).cos() * 0.08) * dt;
                let floor = height(g.p) + g.radius * 0.6;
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
    pub fn bite(
        &mut self,
        id: usize,
        kind: Species,
        individual: usize,
        can_take: impl FnOnce(&Grain) -> bool,
    ) -> bool {
        let who = if kind == Species::Angel {
            Eater::Angel
        } else {
            Eater::Tetra
        };
        let Some(g) = self.grains[id] else {
            return false;
        };
        if g.held || g.claims & who as u8 == 0 || !can_take(&g) {
            return false;
        }
        self.consume(id, Some((kind, individual)));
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
        let pose = |g: &Grain| {
            let p = g.before.lerp(g.p, blend);
            Pose {
                center: [p.0, p.1, p.2, g.radius],
                attitude: [g.phase, 0.28 * g.phase.sin(), 0., 0.],
                ..Pose::default()
            }
        };
        for (out, g) in poses.iter_mut().zip(&self.grains) {
            *out = g.as_ref().map_or_else(Pose::default, pose);
        }
        for f in &self.finishing {
            poses[f.id] = pose(&f.grain);
            if f.fish.is_none() {
                poses[f.id].center[3] *= 1. - blend;
            }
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
        assert!(!food.bite(id, Species::Cardinal, 0, |g| g.in_reach(first + V::UP, 0.1)));
        assert!(food.bite(id, Species::Cardinal, 0, |g| g.in_reach(grain.p, 0.1)));
        assert!(!food.bite(id, Species::Angel, 0, |_| true));
        assert_eq!(food.scatter(), 0);
        assert_eq!(food.visible_count(), SLOTS);
        food.step(crate::aquarium::DT);
        assert_eq!(food.visible_count(), SLOTS - 1);
        assert_eq!(food.scatter(), 1);
        assert_eq!(food.bites, [(Species::Cardinal, 0, id)]);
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
