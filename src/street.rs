use super::{Mesh, V, math::Rng, mesh::Skin};
use crate::scene::Material as Mat;
use std::f32::consts::{PI, TAU};

mod aggregate;
mod cover;
mod estate;
mod hollow;
mod litter;
mod poles;
mod route;
mod stones;
pub use stones::Stones;
pub mod shoreline;
mod verge;
pub use hollow::{HOLLOWS, Hollow};
use route::Section;

/// Fixed morning sun shared by scenery generation, the light bakes and both renderers.
pub fn sun() -> V {
    V(-0.74, 0.65, 0.06).unit()
}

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

struct Ground {
    y: f32,
    inset: f32,
    drop: f32,
    silt: f32,
}

fn weathered(x: f32, z: f32) -> Ground {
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
    let mut nearest = HOLLOWS[0];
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
            nearest = pool;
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
    nearest.erode(x, z, h, rough, inset)
}

fn ground(x: f32, z: f32) -> Ground {
    let mut g = weathered(x, z);
    g.y = cover::seat(x, z, g.y);
    g
}

pub fn height(x: f32, z: f32) -> f32 {
    sample_height(x, z, ground)
}

fn sample_height(x: f32, z: f32, ground: impl Fn(f32, f32) -> Ground) -> f32 {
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
/// Is the underlying road or soil below the still water level? This
/// intentionally ignores objects on the bed. Use Waterline for wave sources.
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
    let skin = Mat::Pavement.skin(WHITE);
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
        let mut v = Mat::Pavement.skin(WHITE * cover::patch(x, z)).v(
            V(x, g.y, z),
            V(dx, 2. * STEP, dz).unit(),
            g.inset,
            g.drop,
            x,
        );
        // Unused deformation channels on the static road. Interpolate
        // the same deposits and fault line that shape this mesh.
        v.jaw_gill = [g.silt, hollow::split(x, z)];
        v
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

// Turn a profile about a coordinate axis. Duplicate rings between faces to keep
// sharp changes in the normals at the drip skirts and drum rims.
fn turn(m: &mut Mesh, skin: Skin, base: V, axis: V, profile: &[(f32, f32)], sides: usize) {
    let radial = if axis.2.abs() > 0.9 {
        V(1., 0., 0.)
    } else {
        V(0., 0., 1.)
    };
    let side = axis.cross(radial);
    for pair in profile.windows(2) {
        let [(a, r), (b, s)] = [pair[0], pair[1]];
        m.patch(sides, 1, |u, v| {
            let (sn, cs) = (u * TAU).sin_cos();
            let out = side * cs + radial * sn;
            let normal = (out * (b - a) + axis * (r - s)).unit();
            skin.v(
                base + axis * (a + (b - a) * v) + out * (r + (s - r) * v),
                normal,
                u,
                v,
                0.,
            )
        });
    }
}

// Chunks of exposed aggregate accumulate beneath the fractured lip.
pub fn crossing_chip(m: &mut Mesh) {
    // The rounded crown needs less tilt to keep its crest under the
    // original foothold and on the near antenna's side of the return path.
    pebble(m, -3.126, 0.662, 0.0125, V(0.39, 0.38, 0.34), 0.09, 0.8);
}

fn rubble(m: &mut Mesh) {
    for pool in HOLLOWS {
        pool.scatter(m);
    }
    // Retain the small outcrops under the fallen leaves and the stones
    // the far crawler feels along the sheltered side of the inlet.
    let sand = V(0.47, 0.41, 0.33);
    for (x, z, r, tilt, axis) in [
        (-3.130065, -0.39791024, 0.00975, -0.07, 5.66),
        (-3.14751, -0.41250, 0.00988, -0.36, 0.72),
        (0.688565, 1.76057, 0.00860, -0.34, 1.21),
        (0.745871, 1.82672, 0.00450, -0.04, 0.46),
        (1.3195039, -4.6008787, 0.00945, 0.18, 0.86),
        (1.2121422, -4.5370994, 0.00890, -0.41, 3.92),
        (1.2311616, -4.5264983, 0.00906, 0.03, 1.46),
    ] {
        pebble(m, x, z, r, sand, tilt, axis);
    }
    // A low chip on the flooded shelf, across the first trilobite's route.
    crossing_chip(m);
    // An exposed chip on the otherwise bare central patch of sand.
    pebble(m, -3.033, -0.776, 0.012, V(0.44, 0.40, 0.33), -0.18, 0.52);
}

fn pebble(m: &mut Mesh, x: f32, z: f32, r: f32, color: V, tilt: f32, angle: f32) {
    let skin = Mat::Stone.skin(color);
    let base = V(x, height(x, z) - r * 0.12, z);
    aggregate::build(m, base, r, skin, tilt, angle);
}

// These details cast shadows, but are never drawn in the sky reflection.
pub fn drift(m: &mut Mesh) -> Stones {
    cover::build(m);
    let start = m.indices.len();
    rubble(m);
    let mut rng = Rng::new(6278);
    let mut grit = Vec::new();
    for _ in 0..5300 {
        let x = rng.range(-4.36, 4.36);
        let z = rng.range(-9., 9.);
        // Sample the original paving for the random sequence. Installing
        // the lid should only move grains in the actual patch.
        let h = sample_height(x, z, weathered);
        if h.abs() > 0.037 && rng.f() > 0.13 {
            continue;
        }
        let r = rng.range(0.0014, 0.007);
        let c = V(0.52, 0.46, 0.37) * rng.range(0.5, 1.58);
        let Some(h) = cover::grit_height(x, z, h) else {
            continue;
        };
        grit.push((V(x, h, z), r, c));
    }
    // Emit neighbouring stones together so the visibility pass can
    // skip whole patches. Each chip's shape is seeded by its position.
    grit.sort_by_key(|(p, _, _)| ((p.2 * 2.).floor() as i32, (p.0 * 2.).floor() as i32));
    for (p, r, c) in grit {
        aggregate::build(m, p, r, Mat::Grit.skin(c), 0., 0.);
    }
    let stones = Stones::index(m, start);
    // Keep the original six bearings even if the number of wet grains changes.
    litter::build(m, &stones, &mut Rng::new(9_384_258_651_525_507_268));
    stones
}

pub fn greenway(m: &mut Mesh) -> usize {
    for side in [-1., 1.] {
        verge::shoulder(m, side);
    }
    estate::build(m);
    // No service drops across the open ground to the distant blocks.
    poles::build(m, &[]);
    verge::woodland(m)
}
