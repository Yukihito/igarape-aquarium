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
    lag: f32,
}
pub struct Shoal {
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
    fn path(self, t: f32) -> V {
        let a = t - self.lag + 0.22 * (t * 0.76 + self.phase).sin();
        let o = self.offset;
        let flutter = (t * 0.85 + self.phase).sin() * 0.030;
        match self.kind {
            Species::Cardinal => {
                let p = a * 0.185 + 0.12;
                V(
                    3.52 * p.sin() + o.0,
                    1.83 + o.1 + 0.31 * (p * 2.).sin() + flutter,
                    0.75 + o.2
                        + 0.89 * p.cos()
                        + 0.16 * (p * 3.).sin()
                        + 0.19 * (t * 0.72 + self.phase).sin(),
                )
            }
            Species::Rummy => {
                let p = a * 0.145 + 2.73;
                V(
                    3.64 * p.sin() + o.0,
                    2.64 + o.1 + 0.28 * (p * 2. + 0.2).cos() + flutter,
                    -0.60 + o.2 + 0.98 * p.cos() + 0.17 * (t * 0.65 + self.phase).sin(),
                )
            }
            Species::Angel => {
                let p = a * 0.105 + self.phase;
                V(
                    2.55 * p.sin() + o.0,
                    2.01 + o.1 + 0.34 * (p * 1.9 + 0.2).sin() + flutter * 0.5,
                    1.35 + o.2 + 0.82 * p.cos(),
                )
            }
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

    fn pose(self, t: f32) -> Pose {
        let p = self.path(t);
        let d = (self.path(t + 0.07) - self.path(t - 0.07)).unit();
        let yaw = d.2.atan2(d.0);
        let pitch = d.1.clamp(-0.48, 0.48).asin();
        Pose {
            center: [p.0, p.1, p.2, self.scale],
            breathing: self.breathing(t),
            attitude: [
                yaw,
                pitch,
                self.phase
                    + t * if self.kind == Species::Angel {
                        4.0
                    } else {
                        9.7
                    },
                if self.kind == Species::Angel {
                    0.58
                } else {
                    1.
                },
            ],
        }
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
                        V(0., [0.34, -0.43, 0.22][i], [0.51, -0.15, -1.10][i])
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
                    lag: if angel {
                        0.
                    } else {
                        (i as f32 / n as f32 - 0.5) * 6.7 + rng.range(-0.5, 0.5)
                    },
                };
                f.model(mesh, fish.len());
                fish.push(f);
            }
            first..fish.len()
        });
        Self { fish, groups }
    }
    pub fn poses(&self, t: f32) -> Vec<Pose> {
        let mut poses = vec![Pose::default(); self.fish.len()];
        self.update(t, &mut poses);
        poses
    }
    pub fn update(&self, t: f32, out: &mut [Pose]) {
        for (o, f) in out.iter_mut().zip(&self.fish) {
            *o = f.pose(t);
        }
        // Short-range separation leaves the school free to compress during a turn.
        for i in 1..out.len() {
            let (previous, current) = out.split_at_mut(i);
            let a = &mut current[0].center;
            for other in previous {
                let b = &mut other.center;
                let delta = V(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
                let distance = delta.len();
                let spacing = 0.44 * (a[3] + b[3]);
                if distance < spacing && distance > 0.0001 {
                    let push = delta * ((spacing - distance) * 0.5 / distance);
                    for (k, shift) in [push.0, push.1, push.2].into_iter().enumerate() {
                        a[k] += shift;
                        b[k] -= shift;
                    }
                }
            }
        }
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
