use super::{Mesh, V, math::Rng, mesh::Skin};
use std::f32::consts::{PI, TAU};

mod poles;
mod route;
pub mod shoreline;
mod verge;
use route::Section;

const EDGE: f32 = 4.4;
const NX: usize = 320;
const NZ: usize = 800;
const STEP: f32 = 2. * EDGE / NX as f32;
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

// Each flooded stretch has a worn hollow and an unbroken shallow shelf.
// Lengths are in metres, with the shelf extending towards positive Z.
#[derive(Clone, Copy)]
pub struct Hollow {
    pub x: f32,
    pub z: f32,
    pub width: f32,
    pub length: f32,
    pub shelf: f32,
    depth: f32,
}

pub const HOLLOWS: [Hollow; 3] = [
    Hollow {
        x: -3.20,
        z: -0.43,
        width: 0.51,
        length: 0.73,
        shelf: 1.57,
        depth: 0.25,
    },
    Hollow {
        x: 0.40,
        z: 1.94,
        width: 0.87,
        length: 1.08,
        shelf: 2.08,
        depth: 0.29,
    },
    Hollow {
        x: 1.63,
        z: -4.68,
        width: 1.06,
        length: 1.27,
        shelf: 2.49,
        depth: 0.32,
    },
];

impl Hollow {
    // Positive on the sand side. Break the outline up at three scales, but
    // keep an unbroken core wide enough to turn in under the chipped edge.
    fn inset(self, x: f32, z: f32) -> f32 {
        let u = (x - self.x) / self.width;
        let v = (z - self.z) / self.length;
        let d = (u * u + v * v).sqrt();
        if d > 1.6 {
            return -1.;
        }
        let broken = 0.195 * noise(3.1 * x, 3.1 * z)
            + 0.064 * noise(11. * x, 11. * z)
            + 0.036 * noise(30. * x, 30. * z);
        self.width * (1. - d + broken * ease((d - 0.53) * 3.1))
    }
}

struct Ground {
    y: f32,
    inset: f32,
    drop: f32,
}

fn ground(x: f32, z: f32) -> Ground {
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
    let mut inset: f32 = -1.;
    let mut depth = 0.;
    for pool in HOLLOWS {
        let u = (x - pool.x) / (pool.width + 0.064);
        let v = (z - pool.z - 0.32 * pool.shelf) / (pool.shelf + 0.25);
        let d = (u * u + v * v).sqrt();
        h = h.min(
            -0.093
                + 0.06 * ease((d - 0.94) * 2.)
                + 0.13 * ease((d - 1.32) * 2.)
                + rough * (0.44 + 1.46 * ease((d - 1.04) * 3.)),
        );
        let inside = pool.inset(x, z);
        if inside > inset {
            inset = inside;
            depth = pool.depth;
        }
    }
    // A washout below the missing kerb drains into a pocket of wet soil.
    // Keep the deeper hollow and its swimming shelf untouched.
    if x > 2.45 {
        let d = (z + 5.28 + 0.17 * noise(x * 2., z)).abs();
        let wash = ease((x - 2.45) / 0.75) * ease((1.74 - d) / 0.73);
        h += wash * ((-0.042 + rough * 0.83) - h).min(0.);
    }
    let end = ease((z.abs() - 8.) * 0.42);
    h = h.clamp(-0.128, 0.045) * (1. - end) + 0.035 * end;
    // A short, steep fracture exposes the road base, followed by a sloping
    // apron of loose aggregate and a much gentler silt bed.
    let mut y = h;
    if inset > -0.025 {
        let lip = 0.056 * ease((inset + 0.025) / 0.063);
        let bed = -depth + rough * 0.42 + 0.009 * noise(4.8 * x, 4.8 * z);
        y -= lip;
        y += (bed - y) * ease((inset - 0.014) / 0.186);
    }
    Ground {
        y,
        inset,
        drop: h - y,
    }
}

pub fn height(x: f32, z: f32) -> f32 {
    // Match Mesh::grid's diagonal exactly. A centimetre-sized stone
    // sampled from the continuous field can otherwise float off a cliff.
    let i = (x + EDGE) / STEP;
    let j = (z + 11.) / STEP;
    let (u, v) = (i - i.floor(), j - j.floor());
    let (x0, z0) = (i.floor() * STEP - EDGE, j.floor() * STEP - 11.);
    let b = ground(x0 + STEP, z0).y;
    let c = ground(x0, z0 + STEP).y;
    if u + v <= 1. {
        ground(x0, z0).y * (1. - u - v) + b * u + c * v
    } else {
        ground(x0 + STEP, z0 + STEP).y * (u + v - 1.) + b * (1. - v) + c * (1. - u)
    }
}
pub fn flooded(x: f32, z: f32) -> bool {
    if x.abs() <= EDGE {
        z.abs() < 11. && height(x, z) < 0.
    } else {
        x > EDGE && verge::soil(1., x - EDGE, z) < 0.
    }
}

fn road(x: f32, z: f32) -> V {
    V(x, height(x, z), z)
}
pub fn pavement(m: &mut Mesh) {
    let skin = Skin::new(0, WHITE);
    // Reuse the actual mesh heights for normals, including the broken rim.

    let mut grid = Vec::with_capacity((NX + 1) * (NZ + 1));
    for j in 0..=NZ {
        for i in 0..=NX {
            grid.push(ground(i as f32 * STEP - EDGE, j as f32 * STEP - 11.));
        }
    }
    let at = |i: usize, j: usize| &grid[j * (NX + 1) + i];
    m.grid(NX, NZ, |i, j| {
        let g = at(i, j);
        let x = i as f32 * STEP - EDGE;
        let z = j as f32 * STEP - 11.;
        let dx = at(i.saturating_sub(1), j).y - at((i + 1).min(NX), j).y;
        let dz = at(i, j.saturating_sub(1)).y - at(i, (j + 1).min(NZ)).y;
        skin.v(
            V(x, g.y, z),
            V(dx, 2. * STEP, dz).unit(),
            g.inset,
            g.drop,
            x,
        )
    });
    for side in [-1., 1.] {
        m.grid(1, 110, |i, j| {
            let x = EDGE * (2. * i as f32 - 1.);
            let z = side * (11. + j as f32 * 0.5);
            let section = Section::at(z);
            skin.v(
                section.point(V(x, 0.035, z)),
                section.normal(V::UP),
                -1.,
                0.,
                x,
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

// Chunks of exposed aggregate accumulate beneath the fractured lip.
fn rubble(m: &mut Mesh) {
    let mut rng = Rng::new(1143);
    for pool in HOLLOWS {
        for _ in 0..(1850. * pool.width * pool.length) as usize {
            let (s, c) = rng.range(0., TAU).sin_cos();
            let radius = 0.99 - rng.f().powi(2) * 0.98;
            let x = pool.x + pool.width * radius * c;
            let z = pool.z + pool.length * radius * s;
            let g = ground(x, z);
            if g.inset < 0.032 {
                continue;
            }
            let edge = 1. - ease((g.inset - 0.06) / 0.18);
            if edge < 0.1 && rng.f() < 0.52 {
                continue;
            }
            let r = rng.range(0.003, 0.010) + edge * rng.f().powi(3) * 0.023;
            let color = V(0.495, 0.433, 0.34) * rng.range(0.58, 1.42);
            let tilt = rng.range(-0.45, 0.45);
            let skin = Skin::new(10, color);
            let base = V(x, height(x, z) - r * 0.12, z);
            let (sa, ca) = rng.range(0., TAU).sin_cos();
            m.patch(6, 4, |u, v| {
                let (a, b) = (TAU * u).sin_cos();
                let (h, l) = ((v - 0.5) * PI).sin_cos();
                let along = V(ca, 0., sa) * (b * l);
                let side = V(-sa, 0., ca) * (a * l);
                let p = base + (along * 1.38 + side * 0.82 + V::UP * (h * 0.67 + tilt * a * l)) * r;
                skin.v(
                    p,
                    (along * 0.72 + side * 1.2 + V::UP * (h * 1.51)).unit(),
                    u,
                    v,
                    0.,
                )
            });
        }
    }
}

// These details cast shadows, but are never drawn in the sky reflection.
pub fn drift(m: &mut Mesh) {
    rubble(m);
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
        m.ellipsoid(V(x, h, z), V(r * 1.3, r * 0.52, r), Skin::new(18, c), 6);
    }
    for (x, z) in [
        (-3.16, 0.92),
        (-3.12, -0.41),
        (-3.86, 0.26),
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

pub fn greenway(m: &mut Mesh) -> usize {
    let mut rng = Rng::new(278);
    let mut services = Vec::new();
    let charcoal = Skin::new(1, V(0.21, 0.225, 0.25));
    for s in [-1., 1.] {
        verge::shoulder(m, s);
        for k in -6i32..=6 {
            let z = k as f32 * 7.2;
            let h = rng.range(2.2, 3.7);
            let h = if k <= -3 { h * 0.78 } else { h };
            let home = V(s * rng.range(16., 20.), h * 0.5, z);
            let wall = Skin::new(1, V(0.94, 0.91, 0.855) * rng.range(0.8, 1.06));
            // Sample every plot above, including vacant ones, so the distant
            // roofs keep their positions and colours. Leave both shoulders
            // open until the bend and stagger the houses beyond the rise.
            let outside_bend = s < 0. && (-5..=-3).contains(&k);
            let uphill = k == 6 || (s < 0. && k == 5);
            if !outside_bend && !uphill {
                continue;
            }
            let site = Section::at(z);
            let start = m.vertices.len();
            if s < 0. && k.abs() <= 3 {
                services.push(
                    site.point(
                        home + V(2.72, h * 0.5 - 0.27, if k % 2 == 0 { 2.35 } else { -2.35 }),
                    ),
                );
            }
            block(m, home - V::UP * 0.24, V(2.7, h * 0.5 + 0.24, 3.), wall);
            let eaves = home + V::UP * h * 0.5;
            let pitch = 0.87 + 0.21 * (k as f32 * 2.1).cos();
            block(m, eaves, V(2.98, 0.072, 3.25), charcoal);
            for face in [
                V(2.98, 0., 0.),
                V(-2.98, 0., 0.),
                V(0., 0., 3.25),
                V(0., 0., -3.25),
            ] {
                let along = V::UP.cross(face.unit());
                let width = if face.0 == 0. { 2.98 } else { 3.25 };
                m.patch(1, 1, |u, v| {
                    let q = face + along * ((2. * u - 1.) * width);
                    let ridge = V(0., pitch, q.2 * (0.27 / 3.25));
                    charcoal.v(
                        eaves + V::UP * 0.072 + q.lerp(ridge, v),
                        (V::UP + face.unit() * 0.38).unit(),
                        u,
                        v,
                        0.,
                    )
                });
            }
            block(
                m,
                eaves + V::UP * (pitch + 0.085),
                V(0.085, 0.055, 0.34),
                charcoal,
            );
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
            site.place(m, start);
        }
    }
    poles::build(m, &services);
    verge::woodland(m)
}
