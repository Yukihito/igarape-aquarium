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

pub struct Aquarium {
    tick: u64,
    food: Food,
    shrimp: Foragers,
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
            fish,
            angels,
            tetras,
        }
    }

    pub fn restart(&mut self) {
        (self.angels, self.tetras) = self.fish.swimmers();
        self.food = Food::default();
        self.shrimp.reset();
        self.tick = 0;
    }

    pub fn group(&self, kind: Species) -> std::ops::Range<usize> {
        self.fish.group(kind)
    }

    pub fn food(&self) -> &Food {
        &self.food
    }

    pub fn feed(&mut self) -> usize {
        self.food.scatter()
    }

    pub fn feed_shrimp(&mut self) -> bool {
        self.food.drop_wafer(self.shrimp.feeding_spot())
    }

    pub fn shrimp_meals(&self) -> [Option<usize>; shrimp::COUNT] {
        self.shrimp.meals()
    }

    fn step(&mut self) {
        self.food.bites.clear();
        if self.food.count > 0 {
            self.food.step(DT);
        }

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
        self.fish
            .sample(time, clock.fract() as f32, &self.tetras, &self.angels, fish);
    }

    pub fn sample_floor(&self, time: f64, shrimp: &mut [Pose], grains: &mut [Pose]) -> (LegRig, V) {
        let blend = (time * RATE).fract() as f32;
        self.food.sample(blend, grains);
        self.shrimp.sample(blend, shrimp)
    }
}
