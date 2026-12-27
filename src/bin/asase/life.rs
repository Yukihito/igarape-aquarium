use super::{
    Mesh, Pose, V, four,
    mesh::Skin,
    street::{HOLLOWS, Hollow, height, rod},
};
use std::f32::consts::{PI, TAU};

mod spine;
mod wake;
pub use spine::{POSE_COUNT, Poses};
use spine::{SEGMENTS, Spine};
pub use wake::wakes;

// The phase is continuous across the lip. A longer beat occasionally
// carries one turn out of the hollow and along the submerged pavement.
fn swim(pool: Hollow, t: f32, i: f32) -> V {
    let phase = t * (0.277 - 0.041 * i) + i * 4.53 + 0.25;
    let a = phase + 0.092 * (phase * 2.19).sin() - 0.051 * (phase * 3.38).sin();
    let excursion = (0.5 + 0.5 * ((a - PI * 0.5) / 2.).cos()).powi(6);
    let u = (0.51 + 0.054 * (phase * 2.72).sin()) * a.cos();
    let v = (0.51 + 0.047 * (phase * 1.88).cos()) * a.sin();
    let x = pool.x + pool.width * u;
    let z =
        pool.z + pool.length * v + pool.shelf * excursion * (0.74 + 0.043 * (0.72 * phase).sin());
    // Start climbing while still over sand. The broad smooth envelope
    // ignores individual stones and allows room for the head and tail.
    let r = (u * u + ((z - pool.z) / pool.length).powi(2)).sqrt();
    let ascent = ((r - 0.43) / 0.41).clamp(0., 1.);
    let dive = 1. - ascent * ascent * (3. - 2. * ascent);
    let depth = 0.043
        + 0.003 * (phase * 3.1).sin()
        + dive * (0.091 + 0.018 * i + 0.016 * (phase * 1.62).sin());
    V(x, -depth, z)
}

pub const SWIMMERS: usize = HOLLOWS.len();
// Positions relative to the hollow centre, on level sand or on the shelf.
const CRAWLERS: [(usize, f32, f32); 8] = [
    (0, 0.04, 1.03),
    (0, 0.20, 0.85),
    (0, -0.1, -0.19),
    (1, 0.27, -0.29),
    (1, -0.25, 0.18),
    (2, 0.38, 0.29),
    (2, -0.34, 0.16),
    (2, -0.12, -0.46),
];
pub const COUNT: usize = SWIMMERS + CRAWLERS.len();
fn beat_rate(i: f32) -> f32 {
    6.7 + i * 0.34
}

fn beat(t: f32, i: f32) -> f32 {
    t * beat_rate(i) + 0.74 * (1.4 * t + i).sin()
}

fn velocity(index: usize, t: f32) -> V {
    let at = |s| swim(HOLLOWS[index], s, index as f32);
    (at(t + 0.15) - at(t - 0.15)) / 0.3
}

fn swimmer(index: usize, t: f32) -> Pose {
    let i = index as f32;
    let v = velocity(index, t);
    Pose {
        center: four(swim(HOLLOWS[index], t, i), 1. - i * 0.095),
        attitude: four(v.unit(), 0.),
        breathing: [beat(t, i), v.len(), i, 0.],
        ..Pose::default()
    }
}

pub fn sample(state: &mut Poses, t: f32) {
    let poses = &mut state.animals;
    for (index, pose) in poses[..SWIMMERS].iter_mut().enumerate() {
        *pose = swimmer(index, t);
        state.joints[index] = Spine::new(index, t, pose);
    }
    for (i, &(r, u, v)) in CRAWLERS.iter().enumerate() {
        let pool = HOLLOWS[r];
        let a = t * 0.146 + i as f32 * 2.47;
        let theta = a + 0.34 * (2.9 * a).sin();
        let (s, c) = theta.sin_cos();
        let x = pool.x + u + 0.077 * c;
        let z = pool.z + v + 0.069 * s;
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
        for j in 0..SEGMENTS {
            let f = j as f32 / (SEGMENTS - 1) as f32;
            let x = spine::station(j);
            let w = body_shape(x);
            let reach = 0.074 * w.powf(0.78) * (0.61 + 0.39 * (f * PI * 1.37).sin().max(0.));
            let fin = part(id, 7, V(0.76, 0.7, 0.58));
            let start = m.vertices.len();
            m.patch(12, 14, |u, v| {
                let width = (1. - (v * 0.99).powi(4)).sqrt();
                let p = V(
                    x + (u - 0.5) * 0.034 * width - v * v * 0.024,
                    -0.005 + v * 0.008 - 0.004 * u + 0.002 * (u * PI).sin(),
                    s * (0.019 * w + v * reach),
                );
                fin.v(p, V((u - 0.5) * 0.41, 1., -s * 0.12).unit(), u, v, v)
            });
            // The base conforms to the shell. Toward the tip the lobe
            // follows its own segment, not the one it sweeps back over.
            for v in &mut m.vertices[start..] {
                v.jaw_gill = spine::bind(id, v.p.0 + (x - v.p.0) * v.motion);
            }
        }
        let fan = m.vertices.len();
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
        for v in &mut m.vertices[fan..] {
            v.jaw_gill = spine::bind(id, v.p.0);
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
        let start = m.vertices.len();
        radiodont(m, id);
        for v in &mut m.vertices[start..] {
            v.jaw_gill = spine::bind(id, v.p.0);
        }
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
    fn cross_the_lip_safely_and_return_to_sand() {
        let mut poses = Poses::default();
        let mut deep = [0usize; SWIMMERS];
        let mut shallow = [0usize; SWIMMERS];
        let mut last = [V::default(); SWIMMERS];
        let mut on_shelf = [false; SWIMMERS];
        let mut returns = [0; SWIMMERS];
        let mut peak = [0f32; SWIMMERS];
        let mut clearance = [1f32; SWIMMERS];
        let mut top = [1f32; SWIMMERS];
        const STEPS: usize = 12000;
        for step in 0..STEPS {
            let t = step as f32 * 0.05;
            sample(&mut poses, t);
            for (id, p) in poses.animals.iter().enumerate() {
                let [x, y, z, size] = p.center;
                assert!(y < 0.);
                if id >= SWIMMERS {
                    continue;
                }
                let floor = height(x, z);
                if floor < -0.18 && y < -0.08 {
                    deep[id] += 1;
                    returns[id] += usize::from(on_shelf[id]);
                    on_shelf[id] = false;
                } else if floor > -0.13 && y > -0.055 {
                    shallow[id] += 1;
                    on_shelf[id] = true;
                }
                let [a, b, c, _] = p.attitude;
                let f = V(a, b, c);
                if step > 0 {
                    peak[id] = peak[id].max((f - last[id]).len() * 20.);
                }
                last[id] = f;
                // Include the curved tips of the appendages, the tail fan
                // and the stroke envelope on both sides of the trunk.
                for (u, v, below, above) in [
                    (0.195, 0., 0.034, 0.),
                    (0.123, 0.047, 0.024, 0.021),
                    (0.123, -0.047, 0.024, 0.021),
                    (-0.22, 0., 0.007, 0.022),
                    (0.10, 0., 0.026, 0.026),
                    (0., 0.095, 0.028, 0.029),
                    (0., -0.095, 0.028, 0.029),
                ] {
                    let (point, axis) = poses.joints[id].axis(u);
                    let q = V(x, y, z) + (point + axis.cross(V::UP).unit() * v) * size;
                    clearance[id] = clearance[id].min(q.1 - height(q.0, q.2) - below * size);
                    top[id] = top[id].min(-q.1 - above * size);
                }
            }
        }

        for id in 0..SWIMMERS {
            assert!(
                returns[id] >= 6,
                "swimmer {id} stopped visiting the shallows"
            );
            assert!(deep[id] > STEPS / 2);
            assert!((STEPS / 12..STEPS / 3).contains(&shallow[id]));
            assert!(clearance[id] > 0. && top[id] > 0.);
            assert!(peak[id] < 2.6);
        }
    }
}
