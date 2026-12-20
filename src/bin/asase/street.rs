use super::{Mesh, V, math::Rng, mesh::Skin};
use std::f32::consts::{PI, TAU};

const EDGE: f32 = 4.4;
pub const WHITE: V = V(1., 1., 1.);
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn noise(x: f32, z: f32) -> f32 {
    let sample = |x: i32, z: i32| {
        let mut a = (x as u32).wrapping_mul(0x9e3779b1) ^ (z as u32).wrapping_mul(0x34251ea9);
        a = (a ^ (a >> 15)).wrapping_mul(0x7feb352d);
        (a ^ (a >> 16)) as f32 / 2147483648. - 1.
    };
    let (i, j) = (x.floor() as i32, z.floor() as i32);
    let s = ease(x - i as f32);
    let t = ease(z - j as f32);
    let line = |k| sample(i, k) * (1. - s) + sample(i + 1, k) * s;
    line(j) * (1. - t) + line(j + 1) * t
}

// Keep continuous submerged channels below the undulating surface.
// Each channel contains a swimming route with clearance for the lobes.
pub fn height(x: f32, z: f32) -> f32 {
    let rough = 0.015 * noise(x * 3. + 8., z * 3.)
        + 0.007 * noise(x * 8., z * 8.)
        + 0.003 * noise(x * 25., z * 25.);
    let mut h = -0.016 + 0.074 * noise(x * 0.82 + 2., z * 0.68 + 4.) + rough;
    for (a, b, w, l) in [
        (-2.31, 1.08, 0.49, 0.51),
        (-2.31, -0.58, 0.54, 0.53),
        (-3.95, -1.38, 0.44, 0.65),
        (0.28, -1.4, 1.2, 0.8),
        (1.1, 3.3, 1.1, 1.5),
    ] {
        let r = ((x - a) / w).powi(2) + ((z - b) / l).powi(2);
        h = h.max(0.032 - 0.045 * r + rough);
    }
    for route in super::life::ROUTES {
        let d = route.radius(x, z);
        h = h.min(
            -0.093
                + 0.06 * ease((d - 0.94) * 2.)
                + 0.13 * ease((d - 1.32) * 2.)
                + rough * (0.44 + 1.46 * ease((d - 1.04) * 3.)),
        );
    }
    let end = ease((z.abs() - 8.) * 0.42);
    h.clamp(-0.128, 0.045) * (1. - end) + (0.035) * end
}

fn road(x: f32, z: f32) -> V {
    V(x, height(x, z), z)
}
pub fn pavement(m: &mut Mesh) {
    drift(m);
    let skin = Skin::new(0, WHITE);
    m.grid(320, 800, |i, j| {
        let x = EDGE * (i as f32 / 160. - 1.);
        let z = (j as f32 - 400.) * 0.0275;
        let dx = road(x + 0.02, z) - road(x - 0.02, z);
        let dz = road(x, z + 0.02) - road(x, z - 0.02);
        skin.v(road(x, z), dz.cross(dx).unit(), 0., 0., 0.)
    });
    for s in [-1., 1.] {
        m.patch(1, 1, |u, v| {
            skin.v(
                road(EDGE * (2. * u - 1.), s * (11. + v * 55.)),
                V::UP,
                0.,
                0.,
                0.,
            )
        });
    }
}

// Closed box and tapered tube primitives used by both scales of the scene.
fn block(m: &mut Mesh, c: V, h: V, skin: Skin) {
    let axes = [V(h.0, 0., 0.), V(0., h.1, 0.), V(0., 0., h.2)];
    for i in 0..3 {
        for sign in [-1., 1.] {
            let r = axes[i] * sign;
            m.patch(1, 1, |u, v| {
                skin.v(
                    c + r + axes[(i + 1) % 3] * (2. * u - 1.) + axes[(i + 2) % 3] * (2. * v - 1.),
                    r.unit(),
                    u,
                    v,
                    0.,
                )
            });
        }
    }
}
pub fn rod(m: &mut Mesh, skin: Skin, a: V, b: V, r: f32, end: f32, n: usize) {
    let d = (b - a).unit();
    let t = if d.1.abs() > 0.95 {
        V(1., 0., 0.)
    } else {
        V::UP
    };
    let x = d.cross(t).unit();
    let y = d.cross(x);
    m.patch(n, 1, |u, v| {
        let (s, c) = (u * TAU).sin_cos();
        let norm = x * c + y * s;
        skin.v(a.lerp(b, v) + norm * (r + (end - r) * v), norm, u, v, 0.)
    });
}

fn hedge(m: &mut Mesh, rng: &mut Rng, s: f32, z: f32) {
    let y = rng.range(0.36, 0.56);
    let c = V(s * rng.range(5.16, 5.24), y * 0.51, z);
    let size = V(0.65, y * 0.65, 0.73);
    let leaf = V(0.51, 0.67, 0.12) * rng.range(0.76, 1.13);
    m.ellipsoid(c, size * 0.92, Skin::new(3, leaf * 0.53), 12);
    let bloom = rng.f() < 0.18 || (s < 0. && z.abs() < 0.5);
    let count = if z.abs() < 12. { 1250 } else { 205 };
    for i in 0..count {
        let a = rng.range(-1.6, 1.6);
        let b = rng.range(-0.36, 1.54);
        let n = V(-s * a.cos() * b.cos(), b.sin(), a.sin() * b.cos());
        let p = c + V(n.0 * size.0, n.1 * size.1, n.2 * size.2) * rng.range(0.91, 1.16);
        let dir = (n + V(
            rng.range(-0.5, 0.5),
            rng.range(-0.3, 0.9),
            rng.range(-0.8, 0.8),
        ))
        .unit();
        let t = dir.cross(V(0.12, 1., rng.range(-0.5, 0.5))).unit();
        let length = rng.range(0.035, 0.098);
        let color = leaf * rng.range(0.61, 1.23) + V(0.17, 0.15, 0.) * b.sin();
        let skin = Skin::new(3, color);
        m.patch(2, 2, |u, v| {
            let taper = 1. - (2. * v - 1.).abs() * 0.94;
            let q = p + dir * (v * length) + t * ((u - 0.5) * length * 0.55 * taper)
                - V::UP * (u - 0.5).abs() * 0.012;
            skin.v(q, (dir + t * (u - 0.5) + V::UP * 0.6).unit(), u, v, 0.)
        });
        if bloom && i % 29 == 0 {
            let pink = Skin::new(3, V(1., 0.27, 0.49) * rng.range(0.85, 1.3));
            let tip = p + dir * length;
            for k in 0..5 {
                let (sn, cs) = (k as f32 * TAU / 5.).sin_cos();
                let v = t * sn + dir.cross(t) * cs;
                m.ellipsoid(tip + v * 0.017, V(0.015, 0.014, 0.015), pink, 6);
            }
        }
    }
}

// Waterlogged leaves and grit gathered at the margin give the clear
// water a visible bottom and a size reference next to the trilobites.
fn drift(m: &mut Mesh) {
    let mut rng = Rng::new(6278);
    for _ in 0..5300 {
        let x = rng.range(-4.36, 4.36);
        let z = rng.range(-9., 9.);
        let h = height(x, z);
        if h.abs() > 0.037 && rng.f() > 0.13 {
            continue;
        }
        let r = rng.range(0.0014, 0.007);
        let c = V(0.52, 0.46, 0.37) * rng.range(0.5, 1.58);
        m.ellipsoid(V(x, h, z), V(r * 1.3, r * 0.52, r), Skin::new(1, c), 6);
    }
    for (x, z) in [
        (-3.16, 0.92),
        (-3.01, -0.26),
        (-3.79, 0.15),
        (0.71, 1.8),
        (2., -5.),
        (1.5, -4.62),
    ] {
        let angle = rng.range(0., TAU);
        let along = V(angle.cos(), 0., angle.sin());
        let side = along.cross(V::UP);
        let size = rng.range(0.043, 0.083);
        let leaf = Skin::new(9, V(0.55, 0.48, 0.135) * rng.range(0.72, 1.22));
        let base = road(x, z);
        m.patch(8, 12, |u, v| {
            let w = (PI * v).sin().max(0.).powf(0.82) * (0.8 + 0.2 * v);
            let p = base + along * (v * size) + side * ((u - 0.5) * size * w * 0.44);
            let h = height(p.0, p.2) + 0.002 + 0.006 * (u - 0.5).abs() * w;
            leaf.v(V(p.0, h, p.2), (V::UP - side * (u - 0.5)).unit(), u, v, 0.)
        });
        let stem = base + V::UP * 0.002;
        rod(
            m,
            leaf,
            stem,
            stem - along * 0.013 + V::UP * 0.002,
            0.00065,
            0.00042,
            5,
        );
    }
}

pub fn greenway(m: &mut Mesh) {
    let mut rng = Rng::new(278);
    let metal = Skin::new(2, V(0.63, 0.79, 0.61));
    let charcoal = Skin::new(1, V(0.21, 0.225, 0.25));
    for s in [-1., 1.] {
        let x = s * EDGE;
        block(
            m,
            V(x * 3., -0.18, 0.),
            V(8.8, 0.19, 55.),
            Skin::new(1, V(0.26, 0.32, 0.12)),
        );
        for k in -54i32..55 {
            let z = k as f32;
            let kerb = Skin::new(1, V(0.65, 0.635, 0.59) * rng.range(0.84, 1.07));
            block(
                m,
                V(x + s * 0.107, -0.032, z),
                V(0.106, 0.145, 0.4985),
                kerb,
            );
            if k % 2 == 0 && k.abs() < 24 {
                let post = V(x + s * 0.104, 0.113, z + 0.38);
                block(m, post + V::UP * 0.012, V(0.09, 0.012, 0.09), metal);
                for a in [-0.067, 0.067] {
                    for b in [-0.067, 0.067] {
                        let bolt = post + V(a, 0.024, b);
                        rod(m, charcoal, bolt, bolt + V::UP * 0.015, 0.011, 0.01, 6);
                        m.ellipsoid(bolt + V::UP * 0.014, V(0.011, 0.005, 0.011), metal, 8);
                    }
                }
                rod(m, metal, post, post + V::UP * 0.79, 0.038, 0.038, 16);
                m.ellipsoid(post + V::UP * 0.79, V(0.038, 0.021, 0.038), metal, 12);
            }
            if k.abs() < 32 {
                hedge(m, &mut rng, s, z);
            }
        }
        for h in [0.36, 0.63, 0.87] {
            rod(
                m,
                metal,
                V(x + s * 0.104, h, -22.),
                V(x + s * 0.104, h, 22.38),
                0.024,
                0.024,
                12,
            );
        }
        for k in -6..=6 {
            let z = k as f32 * 7.2;
            let h = rng.range(3.3, 6.1);
            let home = V(s * rng.range(12., 18.), h * 0.5, z);
            let wall = Skin::new(1, V(0.94, 0.91, 0.855) * rng.range(0.8, 1.06));
            block(m, home, V(2.7, h * 0.5, 3.), wall);
            block(m, home + V::UP * h * 0.5, V(2.98, 0.11, 3.25), charcoal);
            for w in [-1.8, 0., 1.8] {
                let center = home + V(-s * 2.72, h * 0.5 - 1.2, w);
                block(
                    m,
                    center,
                    V(0.04, 0.61, 0.71),
                    Skin::new(1, V(0.36, 0.43, 0.47)),
                );
                block(m, center + V::UP * 0.63, V(0.19, 0.043, 0.84), charcoal);
                block(m, center - V(0.09 * s, 0., 0.), V(0.02, 0.62, 0.025), wall);
            }
        }
    }
    // Gardens and low buildings beyond the pedestrian section close
    // the vanishing point without putting facades next to the path.
    for s in [-1., 1.] {
        for k in -6..=6 {
            let x = k as f32 * 2.2;
            let y = rng.range(0.85, 1.44);
            let c = V(x, y * 0.56, s * rng.range(22.0, 25.));
            let color = V(0.32, 0.48, 0.13) * rng.range(0.7, 1.05);
            m.ellipsoid(c, V(1.65, y, 1.3), Skin::new(3, color), 10);
            for _ in 0..80 {
                let a = rng.range(0., TAU);
                let h = rng.range(0., 1.2);
                let p = c + V(
                    a.sin() * h.cos() * 1.58,
                    h.sin() * y,
                    a.cos() * h.cos() * 1.26,
                );
                m.ellipsoid(
                    p,
                    V(0.28, 0.28, 0.28) * rng.range(0.62, 1.13),
                    Skin::new(3, color * rng.range(0.72, 1.2)),
                    6,
                );
            }
        }
    }
    for pole in -2..=2 {
        let z = pole as f32 * 17. + 4.;
        rod(
            m,
            Skin::new(1, V(0.49, 0.49, 0.48)),
            V(-5.7, 0., z),
            V(-5.7, 8., z),
            0.15,
            0.092,
            12,
        );
        block(m, V(-5.7, 7.6, z), V(1.1, 0.044, 0.051), charcoal);
        for i in 0..5 {
            let x = -6.6 + i as f32 * 0.46;
            let wire = |j: usize| {
                let u = j as f32 / 18.;
                V(x, 7.62 - 2.35 * u * (1. - u), z + 17. * u)
            };
            for j in 0..18 {
                rod(m, charcoal, wire(j), wire(j + 1), 0.018, 0.018, 6);
            }
        }
    }
}
