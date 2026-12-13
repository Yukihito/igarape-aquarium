//! Static gravel sorted by the bed relief and the footprints of rocks and roots.
use super::{GRAVEL_MATERIAL, GRAVEL_SEED, Mesh, Rng, Skin, TAU, V, bed, channel, sand_height};

const STEP: f32 = 0.06;
const WIDTH: usize = 280;
const DEPTH: usize = 208;
const MAX_RADIUS: f32 = 0.16;
const SHAPE_SEED: u64 = 0xae14_788c_4b06_f3a1;
const CELLS: usize = WIDTH * DEPTH;

fn cell(x: f32, z: f32) -> usize {
    let i = ((x + 8.4) / STEP) as usize;
    let j = ((z + 7.5) / STEP) as usize;
    j.min(DEPTH - 1) * WIDTH + i.min(WIDTH - 1)
}

// A branch passing overhead must not collect gravel below its whole shadow.
fn distances(mesh: &Mesh, first: usize) -> Vec<f32> {
    let mut map = vec![1_f32; CELLS];
    for tri in mesh.indices[first..].chunks_exact(3) {
        let points = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].p);
        if points.iter().all(|p| p.1 > 0.95) {
            continue;
        }
        super::sample_xz(points, STEP * 0.5, |V(x, y, z)| {
            if y <= bed(x, z) + 0.045 {
                map[cell(x, z)] = 0.;
            }
        });
    }
    // Propagate distance for the narrow strip where fragments accumulate.
    for i in 0..CELLS {
        if map[i] != 0. {
            continue;
        }
        let (x, z) = (i % WIDTH, i / WIDTH);
        for j in z.saturating_sub(9)..=(z + 9).min(DEPTH - 1) {
            for k in x.saturating_sub(9)..=(x + 9).min(WIDTH - 1) {
                let d = (x.abs_diff(k).pow(2) + z.abs_diff(j).pow(2)) as f32;
                let slot = &mut map[j * WIDTH + k];
                *slot = slot.min(STEP * d.sqrt());
            }
        }
    }
    map
}

fn hollow(x: f32, z: f32) -> f32 {
    // Opposite samples cancel a uniform slope.
    let rim = (bed(x - 0.46, z) + bed(x + 0.46, z) + bed(x, z - 0.46) + bed(x, z + 0.46)) * 0.25;
    ((rim - bed(x, z)) / 0.026).clamp(0., 1.)
}

#[derive(Clone, Copy)]
struct Pebble {
    x: f32,
    z: f32,
    radius: f32,
}

// Test both radii, even if the smaller fragment arrived first.
fn crowded(grid: &[Option<Pebble>], i: usize, stone: Pebble) -> bool {
    let (x, z) = (i % WIDTH, i / WIDTH);
    let reach = ((stone.radius + MAX_RADIUS) / STEP).ceil() as usize;
    for row in z.saturating_sub(reach)..=(z + reach).min(DEPTH - 1) {
        let start = row * WIDTH + x.saturating_sub(reach);
        let end = row * WIDTH + (x + reach).min(WIDTH - 1);
        for other in grid[start..=end].iter().flatten() {
            let d2 = (stone.x - other.x).powi(2) + (stone.z - other.z).powi(2);
            if d2 < (0.86 * (stone.radius + other.radius)).powi(2) {
                return true;
            }
        }
    }
    false
}

fn deposits(map: &[f32], count: usize) -> Vec<Pebble> {
    let mut rng = Rng::new(GRAVEL_SEED);
    let mut stones = Vec::with_capacity(count);
    let mut occupied = vec![None; CELLS];
    for _ in 0..count * 30 {
        if stones.len() == count {
            break;
        }
        let x = rng.range(-8., 8.);
        let z = rng.range(-7., 4.5);
        let edge = (1. - map[cell(x, z)] / 0.58).max(0.);
        let low = hollow(x, z);
        let bank = ((x - channel(z)).abs() / 2.7).min(1.);
        if rng.f() > 0.055 + 0.055 * bank + 1.1 * edge * edge + 0.33 * low {
            continue;
        }
        // A larger grain with an intermittent tail of smaller chips.
        let size = 0.048 + 0.023 * bank + 0.061 * edge + 0.026 * low;
        let radius = (0.014 + size * rng.f().powf(1.65)).min(MAX_RADIUS);
        let group = (rng.f() * (1.5 + 7.4 * edge + 3.6 * low)) as usize;
        for n in 0..=group {
            let (x, z, r) = if n == 0 {
                (x, z, radius)
            } else {
                let (s, c) = rng.range(0., TAU).sin_cos();
                let d = radius + rng.range(0.018, 0.204);
                (x + d * c, z + d * s, 0.009 + radius * rng.range(0.08, 0.47))
            };
            let i = cell(x, z);
            let stone = Pebble { x, z, radius: r };
            if map[i] < r * 0.7 || occupied[i].is_some() || crowded(&occupied, i, stone) {
                continue;
            }
            occupied[i] = Some(stone);
            stones.push(stone);
            if stones.len() == count {
                break;
            }
        }
    }
    stones
}

pub(super) fn scatter(mesh: &mut Mesh, first: usize, count: usize) {
    let mut rng = Rng::new(SHAPE_SEED);
    for stone in deposits(&distances(mesh, first), count) {
        stone.draw(mesh, &mut rng, 0.);
    }
}

pub(super) fn chip(mesh: &mut Mesh, rng: &mut Rng, p: V, radius: f32) {
    Pebble {
        x: p.0,
        z: p.2,
        radius,
    }
    .draw(mesh, rng, p.1 - sand_height(p.0, p.2));
}

impl Pebble {
    fn draw(self, mesh: &mut Mesh, rng: &mut Rng, lift: f32) {
        let Self { x, z, radius: r } = self;
        let kind = rng.f();
        let chip = kind < 0.32;
        let flat = kind < 0.68;
        let sides = if chip {
            5
        } else if r < 0.04 {
            6
        } else {
            9
        };
        let width = if chip {
            rng.range(0.32, 0.72)
        } else {
            rng.range(0.53, 0.96)
        };
        let thick = if flat {
            rng.range(0.19, 0.4)
        } else {
            rng.range(0.43, 0.73)
        };
        let tilt = rng.range(-0.64, 0.64) * thick;
        let (s, c) = rng.range(0., TAU).sin_cos();
        let slope = V(
            bed(x - 0.05, z) - bed(x + 0.05, z),
            0.1,
            bed(x, z - 0.05) - bed(x, z + 0.05),
        )
        .unit();
        let across = V(c, 0., s).cross(slope).unit();
        let long = (slope.cross(across) + slope * tilt).unit();
        let up = across.cross(long);
        let center =
            V(x, sand_height(x, z) + lift, z) + slope * (rng.range(-0.60, 0.30) * thick * r);
        let colour = match rng.f() {
            t if t < 0.22 => V(0.32, 0.31, 0.30),
            t if t < 0.51 => V(0.51, 0.42, 0.34),
            t if t < 0.80 => V(0.47, 0.46, 0.40),
            _ => V(0.69, 0.61, 0.48),
        };
        let skin = Skin::new(GRAVEL_MATERIAL, colour * rng.range(0.81, 1.13));
        let seed = rng.f();
        let base = mesh.vertices.len() as u32;
        let mut push = |offset: V, n: V| {
            let p = center + offset * r;
            mesh.vertices
                .push(skin.v(p, n, p.1 - sand_height(p.0, p.2) - lift, seed, 0.));
        };
        push(-up * thick, -up);
        push(up * thick, up);
        let bevel = if flat { 0.78 } else { 0.62 };
        // Flakes often taper to one end, with a broken corner on the other.
        let taper = if chip { 0.46 } else { (seed - 0.5) * 0.42 };
        for j in 0..sides {
            let angle = (j as f32 + rng.range(-0.17, 0.17)) * TAU / sides as f32;
            let (v, u) = angle.sin_cos();
            let out = long * u + across * (v * width * (1. - taper * u));
            let side = (long * u + across * (v / width)).unit();
            let radial = if chip {
                rng.range(0.58, 1.16)
            } else {
                rng.range(0.84, 1.06)
            };
            let ledge = rng.range(-0.23, 0.17);
            push(
                out * (radial * 0.79) - up * (0.63 * thick),
                (side - up).unit(),
            );
            push(out * radial + up * (thick * ledge), side);
            let crown = if flat { 0.86 } else { 0.75 };
            push(
                out * (radial * bevel) + up * (thick * (crown + ledge * 0.42)),
                (up + side * if flat { 0.17 } else { 0.49 }).unit(),
            );
            let a = base + 2 + 3 * j;
            let b = base + 2 + 3 * ((j + 1) % sides);
            // Join consecutive spokes along the buried rim, shoulder and crown.
            mesh.indices.extend_from_slice(&[base, a, b]);
            for k in [0, 1] {
                let (i, j) = (a + k, b + k);
                mesh.indices
                    .extend_from_slice(&[i, i + 1, j, j, i + 1, j + 1]);
            }
            mesh.indices.extend_from_slice(&[base + 1, b + 2, a + 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habitat::{GRAVEL_COUNT, driftwood, rocks};

    #[test]
    fn only_bed_contacts_collect_sediment() {
        let mut mesh = Mesh::default();
        for (x, lift) in [(-1., 0.), (1., 0.6)] {
            mesh.patch(1, 1, |u, v| {
                let (x, z) = (x + 0.4 * u, 0.4 * v);
                Skin::new(2, V::UP).v(V(x, bed(x, z) + lift, z), V::UP, u, v, 0.)
            });
        }
        let map = distances(&mesh, 0);
        assert_eq!(map[cell(-0.8, 0.2)], 0.);
        assert!((0.1..0.25).contains(&map[cell(-0.44, 0.2)]));
        assert_eq!(map[cell(1.2, 0.2)], 1.);
    }

    #[test]
    fn gravel_concentrates_at_edges_and_in_hollows() {
        let mut mesh = Mesh::default();
        rocks(&mut mesh);
        driftwood(&mut mesh);
        let map = distances(&mesh, 0);
        let stones = deposits(&map, GRAVEL_COUNT);
        assert_eq!(stones.len(), GRAVEL_COUNT);
        let mut area = [0; 3];
        let mut grains = [0; 3];
        let mut largest = [0_f32; 3];
        let region = |x: f32, z: f32| {
            let d = map[cell(x, z)];
            if d == 0. {
                None
            } else if d < 0.32 {
                Some(0)
            } else if hollow(x, z) > 0.52 {
                Some(1)
            } else if (x - channel(z)).abs() < 1. && d > 0.6 {
                Some(2)
            } else {
                None
            }
        };
        for i in 0..CELLS {
            let x = (i % WIDTH) as f32 * STEP - 8.4 + STEP * 0.5;
            let z = (i / WIDTH) as f32 * STEP - 7.5 + STEP * 0.5;
            if x.abs() < 8.
                && (-7.0..4.5).contains(&z)
                && let Some(k) = region(x, z)
            {
                area[k] += 1;
            }
        }
        for stone in stones {
            assert!(map[cell(stone.x, stone.z)] > 0.);
            if let Some(k) = region(stone.x, stone.z) {
                grains[k] += 1;
                largest[k] = largest[k].max(stone.radius);
            }
        }
        // Compare equal areas. The rims collect both the biggest stones
        // and a much larger number of chips than the open channel.
        for k in [0, 1] {
            assert!(grains[k] * area[2] > 2 * grains[2] * area[k]);
        }
        assert!(largest[0] > 1.4 * largest[2]);
    }

    #[test]
    fn every_pebble_breaks_the_sand_surface() {
        let mut mesh = Mesh::default();
        let mut rng = Rng::new(SHAPE_SEED);
        rocks(&mut mesh);
        driftwood(&mut mesh);
        for stone in deposits(&distances(&mesh, 0), GRAVEL_COUNT) {
            let start = mesh.vertices.len();
            stone.draw(&mut mesh, &mut rng, 0.);
            let verts = &mesh.vertices[start..];
            assert!(verts.iter().any(|v| v.uv[0] < 0.));
            assert!(verts.iter().any(|v| v.uv[0] > 0.));
            assert!(verts.iter().all(|v| (v.n.len() - 1.).abs() < 1e-4));
        }
    }
}
