use super::{
    Mesh, Pose, V, four,
    mesh::Skin,
    street::{height, rod},
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub struct Route {
    x: f32,
    z: f32,
    w: f32,
    l: f32,
}
impl Route {
    pub fn radius(self, x: f32, z: f32) -> f32 {
        (((x - self.x) / self.w).powi(2) + ((z - self.z) / self.l).powi(2)).sqrt()
    }
    fn position(self, t: f32, i: f32) -> V {
        // An uneven cruise with short glides and slow lateral excursions.
        let q = t * (0.122 + i * 0.009) + i * 4. + 0.14;
        let a = q + 0.106 * (q * 2.2).sin() - 0.075 * (q * 4.35).sin();
        let x = self.x + self.w * (0.69 + 0.086 * (q * 2.72).sin()) * a.cos();
        let z = self.z + self.l * (0.66 + 0.08 * (q * 1.88).cos()) * a.sin();
        V(x, -0.043 + 0.004 * (q * 3.1).sin(), z)
    }
}

pub const ROUTES: [Route; 3] = [
    Route {
        x: -3.2,
        z: 0.,
        w: 0.55,
        l: 1.81,
    },
    Route {
        x: 0.4,
        z: 2.25,
        w: 1.14,
        l: 2.36,
    },
    Route {
        x: 1.63,
        z: -4.1,
        w: 1.49,
        l: 2.8,
    },
];
pub const SWIMMERS: usize = ROUTES.len();
const CRAWLERS: [(usize, f32, f32); 8] = [
    (0, 0.13, 0.31),
    (0, 0.33, 0.19),
    (0, -0.53, -0.7),
    (1, 0.32, -0.29),
    (1, -0.47, 0.07),
    (2, 0.55, 0.29),
    (2, -0.34, 0.16),
    (2, -0.12, -0.46),
];
pub const COUNT: usize = SWIMMERS + CRAWLERS.len();
pub fn sample(poses: &mut [Pose; COUNT], t: f32) {
    for (index, route) in ROUTES.iter().enumerate() {
        let i = index as f32;
        let p = |s| route.position(s, i);
        let delta = p(t + 0.15) - p(t - 0.15);
        let speed = delta.len() / 0.3;
        let curvature = delta.unit().cross((p(t + 0.5) - p(t)).unit()).1;
        poses[index] = Pose {
            center: four(p(t), 1. - i * 0.095),
            attitude: four(
                V(delta.0, delta.1 * 0.32, delta.2).unit(),
                curvature.clamp(-0.35, 0.35),
            ),
            breathing: [
                t * (6.7 + i * 0.34) + 0.74 * (1.4 * t + i).sin(),
                speed,
                i,
                0.,
            ],
            ..Pose::default()
        };
    }
    for (i, &(r, u, v)) in CRAWLERS.iter().enumerate() {
        let route = ROUTES[r];
        let a = t * 0.146 + i as f32 * 2.47;
        let theta = a + 0.34 * (2.9 * a).sin();
        let (s, c) = theta.sin_cos();
        let x = route.x + u * route.w + 0.077 * c;
        let z = route.z + v * route.l + 0.069 * s;
        let n = V(
            height(x - 0.01, z) - height(x + 0.01, z),
            0.02,
            height(x, z - 0.01) - height(x, z + 0.01),
        )
        .unit();
        poses[SWIMMERS + i] = Pose {
            center: four(V(x, height(x, z) + 0.002, z), 1. - (i % 3) as f32 * 0.12),
            attitude: four(V(-s, 0., c), 0.),
            pelvic: four(n, 0.),
            breathing: [theta * 49., 0., i as f32, 1.],
            ..Pose::default()
        };
    }
}
fn part(id: usize, mat: u8, tint: V) -> Skin {
    Skin {
        animal: id as i16,
        mat,
        tint,
    }
}
fn body_shape(x: f32) -> f32 {
    let taper = ((x + 0.169) / 0.258).clamp(0., 1.);
    let head = (1. - ((x - 0.099).max(0.) / 0.044).powi(2)).max(0.).sqrt();
    (0.17 + 0.83 * taper.powf(0.74)) * head
}
fn radiodont(m: &mut Mesh, id: usize) {
    let shell = part(id, 4, V(0.555, 0.49, 0.37));
    m.patch(96, 36, |u, v| {
        let x = -0.169 + 0.312 * u;
        let (s, c) = (TAU * v).sin_cos();
        let ribs = 1. - 0.042 * (0.5 + 0.5 * (TAU * (x + 0.005 * c) * 48.).cos()).powi(4);
        let w = body_shape(x) * ribs;
        let n = V(
            0.006 * (body_shape(x - 0.001) - body_shape(x + 0.001)) / 0.001,
            c,
            s * 0.68,
        )
        .unit();
        shell.v(V(x, c * 0.024 * w, s * 0.036 * w), n, u, v, 0.)
    });
    let eye = part(id, 5, V(0.115, 0.103, 0.085));
    for s in [-1., 1.] {
        let center = V(0.123, 0.013, 0.047 * s);
        rod(m, shell, V(0.107, 0., 0.019 * s), center, 0.009, 0.004, 14);
        m.ellipsoid(center, V(0.008, 0.0074, 0.0088), eye, 22);
        // Jointed sweep of the paired frontal appendages and inward spines.
        let point = |f: f32| {
            let a = f * 2.24 - 0.39;
            V(
                0.129 + 0.049 * (a.sin() + 0.38),
                -0.007 + 0.015 * (a.cos() - 0.93),
                s * (0.018 + 0.013 * (f * 3.9).sin()),
            )
        };
        for j in 0..14 {
            let f = j as f32 / 14.;
            let a = point(f);
            let b = point(f + 1. / 14.);
            let radius = 0.007 * (1. - 0.87 * f);
            rod(m, shell, a, b, radius, radius * 0.82, 14);
            m.ellipsoid(a, V(1., 1., 1.) * radius * 0.91, shell, 10);
            if j > 1 {
                let tip = a + V(-(0.004 + 0.01 * f), -0.012, -0.009 * s) * (1. - 0.64 * f);
                rod(m, shell, a, tip, radius * 0.37, 0.00013, 7);
                rod(
                    m,
                    shell,
                    a.lerp(tip, 0.62),
                    tip + V(0.003, 0., 0.),
                    radius * 0.17,
                    0.00009,
                    6,
                );
            }
        }
    }
}
fn fins(m: &mut Mesh, id: usize) {
    for s in [-1., 1.] {
        for j in 0..13 {
            let f = j as f32 / 12.;
            let x = 0.101 - 0.248 * f;
            let w = body_shape(x);
            let reach = 0.074 * w.powf(0.78) * (0.61 + 0.39 * (f * PI * 1.37).sin().max(0.));
            let fin = part(id, 7, V(0.76, 0.7, 0.58));
            m.patch(12, 14, |u, v| {
                let width = (1. - (v * 0.99).powi(4)).sqrt();
                let p = V(
                    x + (u - 0.5) * 0.034 * width - v * v * 0.024,
                    -0.005 + v * 0.008 - 0.004 * u + 0.002 * (u * PI).sin(),
                    s * (0.019 * w + v * reach),
                );
                fin.v(p, V((u - 0.5) * 0.41, 1., -s * 0.12).unit(), u, v, v)
            });
        }
        for j in 0..3 {
            let t = j as f32;
            m.patch(10, 12, |u, v| {
                let w = 0.022 * (0.045 + (PI * v).sin()).sqrt();
                let p = V(
                    -0.127 - 0.015 * t - v * (0.068 - 0.005 * t),
                    v * (0.007 + 0.004 * t),
                    s * (0.004 + v * (0.04 - 0.014 * t) + w * (u - 0.5)),
                );
                part(id, 7, V(0.67, 0.62, 0.5)).v(p, V::UP, u, v, v * 0.4)
            });
        }
    }
}
fn trilobite(m: &mut Mesh, id: usize) {
    let shell = part(id, 6, V(0.355, 0.326, 0.285));
    let axial = part(id, 6, V(0.44, 0.395, 0.33));
    m.ellipsoid(V(0., 0.004, 0.), V(0.041, 0.004, 0.022), shell, 24);
    m.ellipsoid(V(0.025, 0.006, 0.), V(0.018, 0.01, 0.024), shell, 24);
    for side in [-1., 1.] {
        m.ellipsoid(
            V(0.029, 0.014, side * 0.009),
            V(0.0029, 0.002, 0.002),
            part(id, 5, V(0.09, 0.08, 0.08)),
            10,
        );
        rod(
            m,
            shell,
            V(0.022, 0.007, side * 0.02),
            V(0.003, 0.004, side * 0.026),
            0.004,
            0.0001,
            8,
        );
        rod(
            m,
            shell,
            V(0.038, 0.005, side * 0.005),
            V(0.062, 0.003, side * 0.019),
            0.0006,
            0.0001,
            6,
        );
    }
    for j in 0..12 {
        let f = j as f32 / 11.;
        let x = 0.015 - 0.053 * f;
        let scale = (1. - 0.91 * f * f).sqrt();
        m.ellipsoid(
            V(x, 0.008 * scale, 0.),
            V(0.0038, 0.009 * scale, 0.0075 * scale),
            axial,
            16,
        );
        for s in [-1., 1.] {
            m.patch(12, 9, |u, v| {
                let (a, b) = (TAU * u).sin_cos();
                let p = V(
                    x - 0.008 * v * v + 0.003 * a,
                    (0.01 - 0.006 * v * v + 0.003 * b) * scale,
                    s * (0.004 + 0.019 * v) * scale,
                );
                shell.v(p, V(a, b, s * v * 0.56).unit(), u, v, 0.)
            });
            let joint = V(x, 0.004, s * 0.014 * scale);
            let end = V(x - 0.012, 0., s * 0.026 * scale);
            rod(m, part(id, 8, shell.tint), joint, end, 0.0012, 0.00023, 5);
        }
    }
}
pub fn geometry(m: &mut Mesh) -> usize {
    for id in 0..SWIMMERS {
        radiodont(m, id);
    }
    for id in SWIMMERS..COUNT {
        trilobite(m, id);
    }
    let opaque = m.indices.len();
    for id in 0..SWIMMERS {
        fins(m, id);
    }
    opaque
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_keep_clear_of_exposed_concrete() {
        let mut poses = [Pose::default(); COUNT];
        for i in 0..1800 {
            sample(&mut poses, i as f32 * 0.2);
            for (id, p) in poses.iter().enumerate() {
                let [x, y, z, _] = p.center;
                assert!(y < 0.);
                if id < SWIMMERS {
                    for d in [-0.18, 0., 0.18] {
                        let floor = height(x + p.attitude[0] * d, z + p.attitude[2] * d);
                        assert!(floor < y - 0.024, "{id} {i} {floor} {y}");
                    }
                }
            }
        }
    }
}
