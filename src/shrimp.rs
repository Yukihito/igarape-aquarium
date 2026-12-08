//! Amano shrimp graze in separate patches of the open sand channel.
use crate::{
    habitat::bed,
    math::{V, shortest},
    mesh::{Mesh, Pose, Skin},
};
use std::f32::consts::{PI, TAU};

struct Patch {
    x: f32,
    z: f32,
    scale: f32,
    phase: f32,
}
const PATCHES: [Patch; 4] = [
    Patch {
        x: 0.54,
        z: 0.40,
        scale: 0.65,
        phase: 0.0,
    },
    Patch {
        x: 1.48,
        z: -0.36,
        scale: 0.50,
        phase: 2.5,
    },
    Patch {
        x: -0.48,
        z: -1.12,
        scale: 0.56,
        phase: 4.1,
    },
    Patch {
        x: 0.68,
        z: -2.16,
        scale: 0.45,
        phase: 1.6,
    },
];

pub const COUNT: usize = PATCHES.len();
const SHELL: u8 = 13;
const DETAIL: u8 = 14;
const FEELER: u8 = 15;
const WALKING_LEG: u8 = 16;
const FEEDING_LEG: u8 = 17;
const SWIMMERET: u8 = 18;
const TAIL_FAN: u8 = 19;

impl Patch {
    fn pose(&self, time: f32) -> Pose {
        let cycle = time * (0.103 + 0.008 * self.phase) + self.phase;
        // Spend part of each cycle stationary. The derivative goes smoothly to
        // zero at either end of the walking interval.
        let interval = (cycle.fract() / 0.61).min(1.);
        let walk = interval * interval * (3. - 2. * interval);
        let gait = 4. * interval * (1. - interval);
        let angle = (cycle.floor() + walk) * 0.73 + self.phase;
        let (s, c) = angle.sin_cos();
        let x = self.x + 0.45 * s;
        let z = self.z + 0.21 * c;
        let dir = V(0.45 * c, 0., -0.21 * s).unit();
        let step = dir * (0.32 * self.scale);
        let slope = (bed(x + step.0, z + step.2) - bed(x - step.0, z - step.2)) / (2. * step.len());
        Pose {
            breathing: [0.; 4],
            center: [x, bed(x, z) + 0.006, z, self.scale],
            attitude: [
                dir.2.atan2(dir.0),
                slope.atan(),
                time * 6.3 + self.phase * 3.1,
                gait,
            ],
        }
    }
}

// The ring profile follows the low tail, arched abdomen and deeper carapace.
// Each station specifies centre height, vertical radius and half width.
const PROFILE: [V; 12] = [
    V(0.109, 0.015, 0.018),
    V(0.128, 0.037, 0.033),
    V(0.163, 0.047, 0.045),
    V(0.204, 0.058, 0.060),
    V(0.240, 0.073, 0.077),
    V(0.257, 0.090, 0.089),
    V(0.257, 0.109, 0.097),
    V(0.247, 0.124, 0.103),
    V(0.238, 0.122, 0.099),
    V(0.233, 0.102, 0.087),
    V(0.237, 0.069, 0.070),
    V(0.238, 0.018, 0.026),
];
fn shell_point(u: f32, v: f32) -> V {
    let u = u.clamp(0., 1.);
    let index = u * (PROFILE.len() - 1) as f32;
    let i = (index as usize).min(PROFILE.len() - 2);
    let V(y, h, w) = PROFILE[i].lerp(PROFILE[i + 1], index - i as f32);
    let ring = if u < 0.56 {
        1. - 0.065 * ((u / 0.56 * 6.) * PI).cos().powi(12)
    } else {
        1.
    };
    let (s, c) = (v * TAU).sin_cos();
    V(-0.49 + 0.87 * u, y + h * s * ring, w * c * ring)
}

// The centreline and radius are interpolated together so adjacent limb
// sections share a ring. Motion weights go from the fixed joint to the tip.
fn filament(mesh: &mut Mesh, skin: Skin, nodes: &[(V, f32)], phase: f32) {
    let last = nodes.len() - 1;
    mesh.patch(7, last, |u, v| {
        let i = (v * last as f32).round() as usize;
        let tangent = (nodes[(i + 1).min(last)].0 - nodes[i.saturating_sub(1)].0).unit();
        let side = tangent.cross(V(0., 0., 1.)).unit();
        let normal = side * (u * TAU).cos() + tangent.cross(side) * (u * TAU).sin();
        let radius = if matches!(skin.mat, WALKING_LEG | FEEDING_LEG | SWIMMERET) {
            0.76 * nodes[i].1
        } else {
            nodes[i].1
        };
        skin.v(nodes[i].0 + normal * radius, normal, phase, v, v * v)
    });
}

fn tail_fan(mesh: &mut Mesh, skin: Skin) {
    for lane in -2_i32..=2 {
        let spread = lane as f32 * 0.062;
        mesh.patch(4, 10, |u, t| {
            let w = (2. * u - 1.) * (0.010 + 0.030 * (PI * t).sin().max(0.).sqrt());
            let p = V(
                -0.45 - (0.20 - 0.017 * lane.abs() as f32) * t,
                0.110 - 0.054 * t + 0.012 * (PI * t).sin() - w.abs() * 0.16,
                spread * (0.15 + 0.85 * t) + w,
            );
            skin.v(p, V::UP, u, t, 0.)
        });
    }
}

fn model(mesh: &mut Mesh, id: usize, scale: f32) {
    let skin = |mat, tint| Skin {
        mat,
        animal: id as i16,
        tint,
    };
    let glass = skin(DETAIL, V(0.64, 0.63, 0.51));
    tail_fan(mesh, skin(TAIL_FAN, V(0.57, 0.58, 0.46)));

    let shell = skin(SHELL, V(scale, 1., 1.));
    mesh.patch(112, 32, |u, v| {
        let dx = shell_point(u + 0.001, v) - shell_point(u - 0.001, v);
        let ring = shell_point(u, v + 0.001) - shell_point(u, v - 0.001);
        shell.v(shell_point(u, v), dx.cross(ring).unit(), u, v, 0.)
    });
    filament(
        mesh,
        glass,
        &[
            (V(0.275, 0.282, 0.), 0.043),
            (V(0.364, 0.281, 0.), 0.023),
            (V(0.485, 0.278, 0.), 0.003),
        ],
        0.,
    );
    for side in [-1., 1.] {
        let point = |x, y, z| V(x, y, z * side);
        let eye = point(0.321, 0.290, 0.095);
        filament(
            mesh,
            glass,
            &[(point(0.27, 0.263, 0.06), 0.024), (eye, 0.021)],
            0.,
        );
        mesh.ellipsoid(
            eye,
            V(0.021, 0.023, 0.022),
            skin(DETAIL, V(0.069, 0.060, 0.043)),
            16,
        );
        mesh.ellipsoid(
            eye + point(0.008, 0.010, 0.016),
            V(0.006, 0.006, 0.004),
            skin(DETAIL, V(0.90, 0.91, 0.78)),
            10,
        );
        for short in [false, true] {
            let (reach, rise) = if short { (0.43, 0.12) } else { (0.89, 0.25) };
            let nodes: Vec<_> = (0..=14)
                .map(|i| {
                    let t = i as f32 / 14.;
                    (
                        point(
                            0.348 + reach * t,
                            0.237 + rise * (PI * 0.85 * t).sin() - 0.044 * t,
                            0.041 + t * if short { 0.14 } else { 0.30 },
                        ),
                        0.0046 * (1. - 0.74 * t),
                    )
                })
                .collect();
            filament(
                mesh,
                skin(FEELER, V(0.80, 0.76, 0.59)),
                &nodes,
                side * 0.75 + rise,
            );
        }
        // Three pairs of walking legs and two smaller, brush-tipped feeding pairs.
        for j in 0..3 {
            let k = j as f32;
            let x = 0.095 - 0.073 * k;
            let nodes = [
                (point(x, 0.178, 0.062), 0.014),
                (point(x - 0.03, 0.124, 0.137), 0.012),
                (point(x - 0.062 - 0.03 * k, 0.091, 0.172), 0.010),
                (point(x - 0.024 - 0.071 * k, 0.013, 0.214), 0.006),
                (point(x - 0.019 - 0.082 * k, 0.006, 0.232), 0.003),
            ];
            filament(
                mesh,
                skin(WALKING_LEG, V(0.76, 0.69, 0.50)),
                &nodes,
                k * 2.13 + side * 1.52,
            );
        }
        for j in 0..2 {
            let x = 0.188 + 0.070 * j as f32;
            let nodes = [
                (point(x, 0.163, 0.056), 0.012),
                (point(x - 0.032, 0.106, 0.101), 0.011),
                (point(x + 0.067, 0.061, 0.111), 0.010),
                (point(x + 0.115, 0.015, 0.108), 0.013),
                (point(x + 0.120, 0.006, 0.110), 0.008),
            ];
            filament(
                mesh,
                skin(FEEDING_LEG, V(0.76, 0.70, 0.53)),
                &nodes,
                j as f32 * 1.84 + side * 1.44,
            );
        }
        for j in 0..5 {
            let u = 0.18 + j as f32 * 0.071;
            let p = shell_point(u, if side > 0. { 0.90 } else { 0.60 });
            filament(
                mesh,
                skin(SWIMMERET, V(0.56, 0.57, 0.42)),
                &[
                    (p, 0.010),
                    (p + point(-0.024, -0.043, 0.011), 0.013),
                    (p + point(-0.077, -0.060, 0.015), 0.004),
                ],
                j as f32 * 0.83,
            );
        }
    }
}

pub fn build(mesh: &mut Mesh, first: usize) {
    for (i, patch) in PATCHES.iter().enumerate() {
        model(mesh, first + i, patch.scale);
    }
}
pub fn update(time: f32, poses: &mut [Pose]) {
    for (pose, patch) in poses.iter_mut().zip(&PATCHES) {
        *pose = patch.pose(time);
    }
}

#[derive(Default)]
pub struct Foragers {
    active: bool,
    previous: [Pose; COUNT],
    current: [Pose; COUNT],
    targets: [Option<usize>; COUNT],
    handling: [f32; COUNT],
}

impl Foragers {
    pub fn step(&mut self, time: f32, dt: f32, food: &mut crate::food::Food) {
        use crate::food::Eater;
        if !self.active && !food.has_settled() {
            return;
        }
        if !self.active {
            update(time - dt, &mut self.current);
        }
        self.previous = self.current;
        self.active = false;
        for (i, (patch, pose)) in PATCHES.iter().zip(&mut self.current).enumerate() {
            let normal = patch.pose(time);
            let [x, _, z, scale] = pose.center;
            let here = V(x, 0., z);
            self.handling[i] = (self.handling[i] - dt).max(0.);
            let meal = if self.handling[i] == 0. {
                food.target(
                    Eater::Shrimp,
                    V(x, bed(x, z), z),
                    4.8,
                    self.targets[i],
                    |g| g.settled,
                )
            } else {
                None
            };
            self.targets[i] = meal.map(|(id, _)| id);
            let destination = meal.map_or(V(normal.center[0], 0., normal.center[2]), |(_, g)| {
                V(g.p.0, 0., g.p.2)
            });
            let delta = destination - here;
            let yaw = pose.attitude[0];
            let turn = shortest(delta.2.atan2(delta.0) - yaw);
            let heading = yaw + turn.clamp(-2.1 * dt, 2.1 * dt);
            let forward = V(heading.cos(), 0., heading.sin());
            let reach = if meal.is_some() { 0.27 * scale } else { 0. };
            let speed = (0.32 * scale + 0.085) * (turn.cos().max(0.));
            let distance = if self.handling[i] > 0. {
                0.
            } else {
                (delta.len() - reach).clamp(0., dt * speed)
            };
            let p = here + forward * distance;
            if let Some((id, _)) = meal {
                let claws = p + forward * (0.30 * scale);
                if food.bite(
                    id,
                    V(claws.0, bed(claws.0, claws.2) + 0.02, claws.2),
                    0.085,
                    Eater::Shrimp,
                ) {
                    self.handling[i] = 2.4;
                }
            }
            if meal.is_none() && self.handling[i] == 0. && delta.len() < 0.06 {
                let home_turn = shortest(normal.attitude[0] - yaw);
                if home_turn.abs() < 2.1 * dt {
                    *pose = normal;
                    continue;
                }
                pose.attitude[0] = yaw + home_turn.clamp(-2.1 * dt, 2.1 * dt);
            } else if self.handling[i] == 0. {
                pose.attitude[0] = heading;
            }
            self.active = true;
            pose.center = [p.0, bed(p.0, p.2) + 0.006, p.2, scale];
            let step = forward * (0.32 * scale);
            pose.attitude[1] = ((bed(p.0 + step.0, p.2 + step.2)
                - bed(p.0 - step.0, p.2 - step.2))
                / (2. * step.len()))
            .atan();
            pose.attitude[2] = normal.attitude[2];
            pose.attitude[3] = (distance / (dt * 0.25)).min(1.);
        }
    }
    pub fn sample(&self, time: f32, blend: f32, out: &mut [Pose]) {
        if !self.active {
            update(time, out);
            return;
        }
        for ((pose, a), b) in out.iter_mut().zip(self.previous).zip(self.current) {
            *pose = b;
            for k in 0..3 {
                pose.center[k] = a.center[k] + (b.center[k] - a.center[k]) * blend;
            }
            pose.attitude[0] = a.attitude[0] + shortest(b.attitude[0] - a.attitude[0]) * blend;
            for k in 1..4 {
                pose.attitude[k] = a.attitude[k] + (b.attitude[k] - a.attitude[k]) * blend;
            }
        }
    }
}
