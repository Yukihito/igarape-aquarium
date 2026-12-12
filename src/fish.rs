pub(crate) use angel::Angels;
pub(crate) use behaviour::Tetras;
mod angel;
mod behaviour;
mod face;
mod pectoral;

use crate::{
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
    population::{ANGELS, CARDINAL, RUMMY, School},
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
    fish: Vec<Fish>,
    groups: [std::ops::Range<usize>; Species::ALL.len()],
}

fn flank(t: f32, kind: Species) -> (f32, f32, f32) {
    let s = (PI * t).sin().max(0.);
    let shoulder = 1. - 0.45 * (1. - t).powi(2);
    let belly = if kind == Species::Angel { 0.39 } else { 0.135 };
    let h = (0.024 * (1. - t) + belly * s.powf(0.72) * shoulder) * (0.77 + 0.27 * t);
    let w = (0.015 * (1. - t) + if kind == Species::Angel { 0.14 } else { 0.096 } * s.powf(0.66))
        * shoulder;
    let mid = 0.026 * s + (if kind == Species::Angel { 0.055 } else { 0.0 }) * (t - 0.5);
    // Leave room for the dark caudal patch above and below the midline.
    if kind == Species::Rummy {
        let stem = (1. - t / 0.14).max(0.).powi(2);
        return (h + 0.018 * stem, w + 0.004 * stem, mid);
    }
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
        let mat = self.kind.material();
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
        if self.kind != Species::Rummy {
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
        }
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
    pub const ALL: [Self; 3] = [Self::Cardinal, Self::Rummy, Self::Angel];

    fn material(self) -> u8 {
        match self {
            Self::Cardinal => 5,
            Self::Rummy => 6,
            Self::Angel => 7,
        }
    }

    pub fn from_key(key: u32) -> Option<Self> {
        Self::ALL.get(key.checked_sub(1)? as usize).copied()
    }
}

impl Fish {
    fn tetra(kind: Species, rng: &mut Rng) -> Self {
        Self {
            kind,
            offset: V(
                rng.range(-0.22, 0.22),
                rng.range(-0.47, 0.47),
                rng.range(-0.62, 0.62),
            ),
            scale: rng.range(0.42, 0.55),
            phase: rng.f() * TAU,
            boldness: rng.f(),
        }
    }
}

impl Shoal {
    pub fn group(&self, kind: Species) -> std::ops::Range<usize> {
        self.groups[kind as usize].clone()
    }

    pub fn new(mesh: &mut Mesh) -> Self {
        let mut fish = Vec::new();
        let groups = Species::ALL.map(|kind| {
            let first = fish.len();
            let mut school = |plan: &School| {
                let mut rng = Rng::new(plan.appearance_seed);
                fish.extend((0..plan.count).map(|_| Fish::tetra(kind, &mut rng)));
            };
            match kind {
                Species::Cardinal => school(&CARDINAL),
                Species::Rummy => school(&RUMMY),
                Species::Angel => fish.extend(ANGELS.iter().map(|profile| Fish {
                    kind,
                    offset: V::default(),
                    scale: profile.scale,
                    phase: profile.phase,
                    boldness: 0.,
                })),
            }
            first..fish.len()
        });
        for (id, f) in fish.iter().enumerate() {
            f.model(mesh, id);
        }
        Self { fish, groups }
    }

    pub(crate) fn build_translucent_fins(&self, mesh: &mut Mesh) {
        for (id, fish) in self.fish.iter().enumerate() {
            pectoral::build(mesh, id, *fish);
            if fish.kind == Species::Rummy {
                // The fork and the clear tips share a membrane. Start its rays
                // inside the last body rings so the root stays buried in a turn.
                let skin = Skin {
                    mat: 8,
                    animal: id as i16,
                    tint: V(fish.kind.material() as f32, 1., fish.phase),
                };
                fin(
                    mesh,
                    skin,
                    [V(-0.48, 0.030, 0.), V(-0.48, -0.026, 0.)],
                    &[
                        V(-0.764, 0.176, 0.),
                        V(-0.748, 0.126, 0.),
                        V(-0.700, 0.075, 0.),
                        V(-0.651, 0.033, 0.),
                        V(-0.639, 0.002, 0.),
                        V(-0.653, -0.030, 0.),
                        V(-0.705, -0.072, 0.),
                        V(-0.742, -0.119, 0.),
                        V(-0.752, -0.164, 0.),
                    ],
                );
            }
        }
    }

    pub fn swimmers(&self) -> (Angels, Tetras) {
        let angels = Angels::new();
        let schools = Species::ALL
            .into_iter()
            .filter(|&kind| kind != Species::Angel)
            .map(|kind| (kind, &self.fish[self.group(kind)]));
        let tetras = Tetras::new(schools, &angels.passages());
        (angels, tetras)
    }

    pub fn len(&self) -> usize {
        self.fish.len()
    }

    pub fn sample(&self, t: f64, blend: f32, tetras: &Tetras, angels: &Angels, out: &mut [Pose]) {
        let range = self.group(Species::Angel);
        tetras.sample(t, blend, self, out);
        angels.sample(t, blend, &self.fish[range.clone()], &mut out[range]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translucent_tail_roots_stay_inside_each_rummy_peduncle() {
        let shoal = Shoal::new(&mut Mesh::default());
        let mut fins = Mesh::default();
        shoal.build_translucent_fins(&mut fins);
        let mut rooted = vec![false; shoal.len()];
        for v in fins.vertices.iter().filter(|v| v.tint.1 == 1.) {
            let id = v.animal as usize;
            assert_eq!(shoal.fish[id].kind, Species::Rummy);
            if v.uv[1] == 0. {
                let station = v.p.0 + 0.51;
                assert!((0.0..0.14).contains(&station));
                let (h, w, mid) = flank(station, Species::Rummy);
                assert!(((v.p.1 - mid) / h).powi(2) + (v.p.2 / w).powi(2) < 1.);
                rooted[id] = true;
            }
        }
        assert!(shoal.group(Species::Rummy).all(|id| rooted[id]));
    }

    #[test]
    fn gill_peak_follows_the_jaw_at_each_fishs_own_period() {
        let shoal = Shoal::new(&mut Mesh::default());
        let mut mean_periods = Vec::new();
        for kind in Species::ALL {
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
