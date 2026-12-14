//! One fixed-step clock for the tank. Inputs modify the current state, and
//! sampling looks one tick ahead to interpolate the displayed instant.
use crate::{
    fish::{Angels, Shoal, Species, Tetras},
    food::Food,
    habitat,
    math::V,
    mesh::{Mesh, Pose},
    shrimp::{self, Foragers, LegRig},
};

pub const RATE: f64 = 8.;
pub const DT: f32 = 1. / RATE as f32;

// A sample just before a tick must stay inside the half-open interval even
// when narrowing from the replay clock to GPU precision.
fn fraction(time: f64) -> f32 {
    ((time * RATE).fract() as f32).min(1_f32.next_down())
}

pub struct Aquarium {
    tick: u64,
    food: Food,
    shrimp: Foragers,
    displayed_meals: [Option<usize>; shrimp::COUNT],
    fish: Shoal,
    angels: Angels,
    tetras: Tetras,
}

impl Aquarium {
    pub fn with_habitat(mesh: &mut Mesh) -> Self {
        habitat::build(mesh);
        Self::populate(mesh)
    }

    #[cfg(test)]
    pub fn without_obstacles() -> Self {
        Self::populate(&mut Mesh::default())
    }

    fn populate(mesh: &mut Mesh) -> Self {
        // Map only stationary scenery, before appending any animal geometry.
        let shrimp = Foragers::new(mesh);
        let fish = Shoal::new(mesh);
        let (angels, tetras) = fish.swimmers();
        Self {
            tick: 0,
            food: Food::default(),
            shrimp,
            displayed_meals: [None; shrimp::COUNT],
            fish,
            angels,
            tetras,
        }
    }

    pub fn restart(&mut self) {
        (self.angels, self.tetras) = self.fish.swimmers();
        self.food = Food::default();
        self.shrimp.reset();
        self.displayed_meals.fill(None);
        self.tick = 0;
    }

    pub fn group(&self, kind: Species) -> std::ops::Range<usize> {
        self.fish.group(kind)
    }

    pub fn food(&self) -> &Food {
        &self.food
    }

    pub fn build_translucent_fins(&self, mesh: &mut Mesh) -> usize {
        self.fish.build_translucent_fins(mesh)
    }

    pub fn feed(&mut self, time: f64) -> usize {
        self.food.scatter(time)
    }

    pub fn feed_shrimp(&mut self, index: usize) -> bool {
        self.food.drop_wafer(self.shrimp.feeding_spot(index))
    }

    pub fn shrimp_meals(&self) -> [Option<usize>; shrimp::COUNT] {
        self.displayed_meals
    }

    fn step(&mut self) {
        self.displayed_meals = self.shrimp.meals();
        self.food.step_on(DT, |p| self.shrimp.floor().height(p));

        // Food priority is intentional. Angels see contenders at tick start.
        // Tetras react to the angels' completed paths, then shrimp see both.
        self.angels.step(&mut self.food, |grain, angel| {
            self.tetras.contender(grain, angel)
        });
        let paths = self.angels.passages();
        self.tetras.step(&paths, &mut self.food);
        let movements = self
            .tetras
            .movements()
            .chain(paths.iter().map(|a| (a.end, (a.end - a.start) / DT)));
        self.shrimp
            .step((self.tick + 1) as f32 * DT, DT, &mut self.food, movements);
        self.tick += 1;
    }

    pub fn poses(&mut self, time: f64) -> Vec<Pose> {
        let mut poses = vec![Pose::default(); self.fish.len()];
        self.update(time, &mut poses);
        poses
    }

    pub fn update(&mut self, time: f64, fish: &mut [Pose]) {
        let clock = time * RATE;
        let target = clock.floor() as u64 + 1;
        if target < self.tick {
            self.restart();
        }
        while self.tick < target {
            self.step();
        }
        let blend = fraction(time);
        self.fish
            .sample(time, blend, &self.tetras, &self.angels, fish);
        for (peck, phase) in self.food.peck_phases(blend) {
            peck.kind
                .feed_pose(&mut fish[self.group(peck.kind).start + peck.fish], phase);
        }
        for (kind, i, _, phase) in self.food.pending_bites(blend) {
            kind.feed_pose(&mut fish[self.group(kind).start + i], phase);
        }
        for &(kind, i, _) in &self.food.bites {
            kind.feed_pose(&mut fish[self.group(kind).start + i], 1. + blend);
        }
    }

    pub fn sample_floor(
        &self,
        time: f64,
        fish: &[Pose],
        shrimp: &mut [Pose],
        grains: &mut [Pose],
    ) -> (LegRig, [V; shrimp::COUNT]) {
        let blend = fraction(time);
        self.food.sample(blend, grains);
        for (peck, phase) in self.food.peck_phases(blend) {
            peck.kind.draw_chip(
                &fish[self.group(peck.kind).start + peck.fish],
                &mut grains[peck.id],
                phase,
            );
        }
        for (kind, i, id, phase) in self.food.pending_bites(blend) {
            kind.draw_in(&fish[self.group(kind).start + i], &mut grains[id], phase);
        }
        self.shrimp.sample(blend, shrimp)
    }
}
