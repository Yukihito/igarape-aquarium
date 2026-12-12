pub(crate) use behaviour::RATE;
mod angel;
mod behaviour;
mod face;

use crate::{
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Cardinal,
    Rummy,
    Angel,
}
#[derive(Clone, Copy)]
struct Fish {
    kind: Species,
    offset: V,
    scale: f32,
    phase: f32,
    boldness: f32,
}
pub struct Shoal {
    pub food: crate::food::Food,
    shrimp: crate::shrimp::Foragers,
    tetras: behaviour::Tetras,
    angels: angel::Angels,
    tick: u64,
    fish: Vec<Fish>,
    groups: [std::ops::Range<usize>; 3],
}

fn flank(t: f32, kind: Species) -> (f32, f32, f32) {
    let s = (PI * t).sin().max(0.);
    let shoulder = 1. - 0.45 * (1. - t).powi(2);
    let belly = if kind == Species::Angel { 0.39 } else { 0.135 };
    let h = (0.024 * (1. - t) + belly * s.powf(0.72) * shoulder) * (0.77 + 0.27 * t);
    let w = (0.015 * (1. - t) + if kind == Species::Angel { 0.14 } else { 0.096 } * s.powf(0.66))
        * shoulder;
    let mid = 0.026 * s + (if kind == Species::Angel { 0.055 } else { 0.0 }) * (t - 0.5);
    (h, w, mid)
}

fn fin(mesh: &mut Mesh, skin: Skin, root: [V; 2], edge: &[V]) {
    let point = |u: f32, v: f32| {
        let q = u.clamp(0., 1.) * (edge.len() - 1) as f32;
        let i = (q as usize).min(edge.len() - 2);
        let outer = edge[i].lerp(edge[i + 1], q - i as f32);
        let base = root[0].lerp(root[1], u);
        base.lerp(outer, v) + V(0., 0., 0.013 * (PI * u).sin() * (PI * v).sin())
    };
    mesh.patch((edge.len() - 1) * 4, 3, |u, v| {
        let n = (point((u + 0.001).min(1.), v) - point((u - 0.001).max(0.), v))
            .cross(point(u, v + 0.001) - point(u, v - 0.001))
            .unit();
        skin.v(point(u, v), n, u, v, 0.)
    });
}
impl Fish {
    fn model(self, mesh: &mut Mesh, id: usize) {
        let angel = self.kind == Species::Angel;
        let mat = match self.kind {
            Species::Cardinal => 5,
            Species::Rummy => 6,
            Species::Angel => 7,
        };
        let skin = Skin {
            mat,
            animal: id as i16,
            tint: V(0.94 + 0.07 * self.phase.sin(), 1., 1.),
        };
        face::body_and_eyes(mesh, self.kind, skin);
        // Fin family and body species share an ID in the tint's first channel.
        let fs = Skin {
            mat: 8,
            tint: V(mat as f32, 0., 0.),
            ..skin
        };
        let tail = Skin {
            tint: V(mat as f32, 1., 0.),
            ..fs
        };
        let th = if angel { 0.31 } else { 0.185 };
        fin(
            mesh,
            tail,
            [V(-0.46, 0.038, 0.), V(-0.46, -0.031, 0.)],
            &[
                V(-0.77, th, 0.),
                V(-0.745, th * 0.61, 0.),
                V(if angel { -0.73 } else { -0.621 }, 0.012, 0.),
                V(-0.76, -th * 0.79, 0.),
                V(-0.77, -th * 0.96, 0.),
            ],
        );
        if angel {
            fin(
                mesh,
                fs,
                [V(0.23, 0.19, 0.), V(-0.39, 0.08, 0.)],
                &[
                    V(0.22, 0.30, 0.),
                    V(0.05, 0.44, 0.),
                    V(-0.37, 0.72, 0.),
                    V(-0.29, 0.41, 0.),
                    V(-0.46, 0.18, 0.),
                ],
            );
            fin(
                mesh,
                fs,
                [V(0.13, -0.19, 0.), V(-0.39, -0.05, 0.)],
                &[
                    V(0.11, -0.27, 0.),
                    V(-0.10, -0.40, 0.),
                    V(-0.40, -0.64, 0.),
                    V(-0.32, -0.30, 0.),
                    V(-0.45, -0.13, 0.),
                ],
            );
            for side in [-1., 1.] {
                fin(
                    mesh,
                    fs,
                    [V(0.20, -0.17, side * 0.053), V(0.14, -0.19, side * 0.046)],
                    &[
                        V(0.17, -0.35, side * 0.08),
                        V(0.028, -0.66, side * 0.092),
                        V(-0.078, -0.82, side * 0.096),
                    ],
                );
            }
        } else {
            fin(
                mesh,
                fs,
                [V(0.093, 0.088, 0.), V(-0.17, 0.06, 0.)],
                &[
                    V(0.06, 0.13, 0.),
                    V(-0.125, 0.25, 0.),
                    V(-0.16, 0.17, 0.),
                    V(-0.22, 0.11, 0.),
                ],
            );
            fin(
                mesh,
                fs,
                [V(-0.09, -0.081, 0.), V(-0.34, -0.032, 0.)],
                &[
                    V(-0.12, -0.115, 0.),
                    V(-0.22, -0.17, 0.),
                    V(-0.37, -0.086, 0.),
                ],
            );
        }
        for side in [-1., 1.] {
            let (h, w, m) = flank(0.65, self.kind);
            let root = V(0.14, m - h * 0.21, side * w * 0.98);
            fin(
                mesh,
                Skin {
                    tint: V(mat as f32, 2., 0.),
                    ..fs
                },
                [root, root + V(-0.03, -0.039, 0.)],
                &[
                    root + V(-0.12, 0.005, side * 0.08),
                    root + V(-0.23, -0.06, side * 0.13),
                    root + V(-0.17, -0.11, side * 0.10),
                ],
            );
        }
    }
    fn breathing(self, t: f32) -> [f32; 4] {
        // Animation rates in cycles per second. The two valves follow one
        // oscillator, independent of the tail beat and camera selection.
        let (rate, jaw, gill) = match self.kind {
            Species::Cardinal => (1.23, 0.016, 0.010),
            Species::Rummy => (1.38, 0.015, 0.009),
            Species::Angel => (0.90, 0.023, 0.016),
        };
        let rate = rate * (1. + 0.075 * (self.phase * 2.31).sin());
        let phase = TAU * t * rate + self.phase + 0.13 * (t * 0.74 + self.phase).sin();
        let opening = |angle: f32| (0.5 - 0.5 * angle.cos()).powi(2);
        [
            jaw * opening(phase),
            gill * opening(phase - TAU * 0.30),
            0.,
            0.,
        ]
    }
}
impl Species {
    pub fn from_key(key: u32) -> Option<Self> {
        match key {
            1 => Some(Self::Cardinal),
            2 => Some(Self::Rummy),
            3 => Some(Self::Angel),
            _ => None,
        }
    }
}
impl Shoal {
    pub fn group(&self, kind: Species) -> std::ops::Range<usize> {
        self.groups[kind as usize].clone()
    }

    pub fn new(mesh: &mut Mesh) -> Self {
        let shrimp = crate::shrimp::Foragers::new(mesh);
        let mut rng = Rng::new(82943);
        let mut fish = Vec::new();
        let groups = [
            (Species::Cardinal, 26),
            (Species::Rummy, 18),
            (Species::Angel, 3),
        ]
        .map(|(kind, n)| {
            let first = fish.len();
            for i in 0..n {
                let angel = kind == Species::Angel;
                let f = Fish {
                    kind,
                    offset: if angel {
                        V::default()
                    } else {
                        V(
                            rng.range(-0.22, 0.22),
                            rng.range(-0.47, 0.47),
                            rng.range(-0.62, 0.62),
                        )
                    },
                    scale: if angel {
                        [1.02, 0.80, 0.69][i]
                    } else {
                        rng.range(0.42, 0.55)
                    },
                    phase: if angel {
                        [-0.57, 1.24, 3.65][i]
                    } else {
                        rng.f() * TAU
                    },
                    boldness: if angel { 0. } else { rng.f() },
                };
                f.model(mesh, fish.len());
                fish.push(f);
            }
            first..fish.len()
        });
        let angels = angel::Angels::new(&fish[groups[2].clone()]);
        let tetras = behaviour::Tetras::new(
            &fish[groups[0].clone()],
            &fish[groups[1].clone()],
            &angels.passages(),
        );
        Self {
            angels,
            food: Default::default(),
            shrimp,
            tick: 0,
            fish,
            groups,
            tetras,
        }
    }
    pub fn shrimp_meals(&self) -> [Option<usize>; crate::shrimp::COUNT] {
        self.shrimp.meals()
    }
    pub fn feed_shrimp(&mut self) -> bool {
        self.food.drop_wafer(self.shrimp.feeding_spot())
    }
    pub fn sample_floor(
        &self,
        time: f64,
        shrimp: &mut [Pose],
        grains: &mut [Pose],
    ) -> (crate::shrimp::LegRig, V) {
        let blend = (time * behaviour::RATE).fract() as f32;
        self.food.sample(blend, grains);
        self.shrimp.sample(blend, shrimp)
    }
    pub fn poses(&mut self, t: f64) -> Vec<Pose> {
        let mut poses = vec![Pose::default(); self.fish.len()];
        self.update(t, &mut poses);
        poses
    }
    pub fn restart(&mut self) {
        let angels = self.group(Species::Angel);
        self.angels = angel::Angels::new(&self.fish[angels.clone()]);
        self.tetras = behaviour::Tetras::new(
            &self.fish[self.group(Species::Cardinal)],
            &self.fish[self.group(Species::Rummy)],
            &self.angels.passages(),
        );
        self.food = Default::default();
        self.shrimp.reset();
        self.tick = 0;
    }
    pub fn update(&mut self, t: f64, out: &mut [Pose]) {
        let angels = self.group(Species::Angel);
        let clock = t * behaviour::RATE;
        let target = clock.floor() as u64 + 1;
        if target < self.tick {
            self.restart();
        }
        while self.tick < target {
            self.food.bites.clear();
            let dt = behaviour::DT;
            if self.food.count > 0 {
                self.food.step(dt);
            }
            self.angels.step(&mut self.food, &self.tetras);
            let angels = self.angels.passages();
            self.tetras.step(&angels, &mut self.food);
            let neighbours = self
                .tetras
                .movements()
                .chain(angels.iter().map(|a| (a.end, (a.end - a.start) / dt)));
            self.shrimp
                .step((self.tick + 1) as f32 * dt, dt, &mut self.food, neighbours);
            self.tick += 1;
        }
        let blend = clock.fract() as f32;
        let (small, large) = out.split_at_mut(angels.start);
        self.tetras
            .sample(t, blend, &self.fish[..angels.start], small);
        self.angels.sample(t, blend, &self.fish[angels], large);
    }
}

#[cfg(test)]
mod breathing_tests {
    use super::*;

    #[test]
    fn gill_peak_follows_the_jaw_at_each_fishs_own_period() {
        let shoal = Shoal::new(&mut Mesh::default());
        let mut mean_periods = Vec::new();
        for kind in [Species::Cardinal, Species::Rummy, Species::Angel] {
            let mut periods = Vec::new();
            for fish in &shoal.fish[shoal.group(kind)] {
                let mut jaw = Vec::new();
                let mut gill = Vec::new();
                let samples: Vec<_> = (0..480).map(|i| fish.breathing(i as f32 / 120.)).collect();
                for (i, window) in samples.windows(3).enumerate() {
                    for (channel, peaks) in [(0, &mut jaw), (1, &mut gill)] {
                        if window[1][channel] > window[0][channel]
                            && window[1][channel] >= window[2][channel]
                        {
                            peaks.push(i + 1);
                        }
                    }
                }
                let period = (jaw[1] - jaw[0]) as f32;
                let next_gill = *gill.iter().find(|&&i| i > jaw[0]).unwrap();
                let lag = (next_gill - jaw[0]) as f32 / period;
                assert!((0.24..0.36).contains(&lag));
                periods.push(period);
            }
            assert!(periods.iter().any(|p| *p != periods[0]));
            mean_periods.push(periods.iter().sum::<f32>() / periods.len() as f32);
        }
        assert!(mean_periods[1] < mean_periods[0] && mean_periods[0] < mean_periods[2]);
    }
}
