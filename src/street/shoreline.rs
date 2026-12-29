//! Static waterline for wave reflection. One centimetre per cell, centred
//! at the origin, in the same XZ coordinates as the wave shaders.
use super::{Mesh, V};
use crate::scene::Material;

pub const WIDTH: usize = 1200;
pub const HEIGHT: usize = 2200;
const WATER: u8 = 1;
const BANK: u8 = 48;
const STONE: u8 = 255;

// Project only solid surfaces. Taking the highest priority at a sample
// keeps submerged triangles from punching holes in exposed concrete.
fn raster(cells: &mut [u8], points: [V; 3], terrain: bool) {
    let [a, b, c] = points.map(|V(x, y, z)| {
        V(
            x * 100. + WIDTH as f32 * 0.5 - 0.5,
            y,
            z * 100. + HEIGHT as f32 * 0.5 - 0.5,
        )
    });
    let x0 = a.0.min(b.0).min(c.0).ceil() as usize;
    let x1 = (a.0.max(b.0).max(c.0).floor() + 1.) as usize;
    let z0 = a.2.min(b.2).min(c.2).ceil() as usize;
    let z1 = (a.2.max(b.2).max(c.2).floor() + 1.) as usize;
    let u = b - a;
    let v = c - a;
    let det = u.0 * v.2 - u.2 * v.0;
    if det.abs() < 1e-6 || x0 >= x1.min(WIDTH) {
        return;
    }
    for j in z0..z1.min(HEIGHT) {
        let z = j as f32 - a.2;
        for i in x0..x1.min(WIDTH) {
            let x = i as f32 - a.0;
            let s = (x * v.2 - z * v.0) / det;
            let t = (z * u.0 - x * u.2) / det;
            if s.min(t) < -1e-5 || s + t > 1.00001 {
                continue;
            }
            let above = a.1 + s * u.1 + t * v.1 >= 0.;
            let cell = &mut cells[j * WIDTH + i];
            if terrain {
                *cell = (*cell).max(if above { BANK } else { WATER });
            } else if above {
                *cell = STONE;
            }
        }
    }
}

// Propagate the nearest dry cell, not the accumulated length of grid
// steps. This keeps circular wavefronts round at the ends of the kerb.
fn sweep(nearest: &mut [usize], i: usize, neighbors: [usize; 4]) {
    if nearest[i] == i {
        return;
    }
    let mut best = nearest[i];
    let square = |j: usize| {
        if j == usize::MAX {
            return 52 * 52;
        }
        let x = (i % WIDTH).abs_diff(j % WIDTH);
        let z = (i / WIDTH).abs_diff(j / WIDTH);
        x * x + z * z
    };
    let mut d = square(best);
    for j in neighbors {
        let candidate = nearest[j];
        let r = square(candidate);
        if r < d {
            best = candidate;
            d = r;
        }
    }
    nearest[i] = best;
}

// RG8: distance to the waterline in 2 mm units, then reflectivity.
// The outermost row and column lie entirely on dry land.
pub fn build(mesh: &Mesh, scenery_end: usize) -> Vec<[u8; 2]> {
    let mut cells = vec![0; WIDTH * HEIGHT];
    for face in mesh.indices[..scenery_end].chunks_exact(3) {
        let kind = Material::decode(mesh.vertices[face[0] as usize].material)
            .expect("validated shore mesh");
        let terrain = matches!(kind, Material::Pavement | Material::Soil);
        if terrain || matches!(kind, Material::Stone | Material::Curb | Material::Grit) {
            let points = [0, 1, 2].map(|k| mesh.vertices[face[k] as usize].p);
            if terrain || points.iter().any(|p| p.1 >= 0.) {
                raster(&mut cells, points, terrain);
            }
        }
    }
    let mut nearest: Vec<_> = cells
        .iter()
        .enumerate()
        .map(|(i, &c)| if c == WATER { usize::MAX } else { i })
        .collect();
    let interior = WIDTH + 1..cells.len() - WIDTH - 1;
    for i in interior.clone() {
        sweep(
            &mut nearest,
            i,
            [i - 1, i - WIDTH - 1, i - WIDTH, i - WIDTH + 1],
        );
    }
    for i in interior.rev() {
        sweep(
            &mut nearest,
            i,
            [i + 1, i + WIDTH + 1, i + WIDTH, i + WIDTH - 1],
        );
    }
    nearest
        .into_iter()
        .enumerate()
        .map(|(i, j)| {
            if i == j {
                return [0, 0];
            }
            if j == usize::MAX {
                return [255, 0];
            }
            let x = (i % WIDTH).abs_diff(j % WIDTH) as f32;
            let z = (i / WIDTH).abs_diff(j / WIDTH) as f32;
            let distance = (x * x + z * z).sqrt() - 0.5;
            [(5. * distance).round() as u8, cells[j]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_kerbs_reflect_and_the_washout_stays_open() {
        let mut m = Mesh::default();
        super::super::verge::shoulder(&mut m, 1.);
        super::super::verge::shoulder(&mut m, -1.);
        super::super::pavement(&mut m);
        let line = build(&m, m.indices.len());
        let sample = |x: i32, z: i32| {
            let i = (x + (WIDTH / 2) as i32) as usize;
            let j = (z + (HEIGHT / 2) as i32) as usize;
            line[j * WIDTH + i]
        };
        // Distances are measured to the face, not to the centre of a block.
        assert_eq!(sample(420, -270), [98, STONE]);
        assert_eq!(sample(-421, 400), [98, STONE]);
        assert_eq!(sample(447, -270), [0, 0]);
        // The former kerb line is open here, with only a soft soil bank.
        assert_eq!(sample(445, -500)[1], BANK);
        for x in 410..460 {
            assert!(sample(x, -500)[0] > 0);
        }
        // A single fallen block has both an exposed top and a submerged tip.
        assert_eq!(sample(445, -594), [0, 0]);
        assert_eq!(sample(425, -594)[1], STONE);
        assert!(sample(434, -577)[0] > 0);
    }

    #[test]
    fn only_the_exposed_part_of_a_sloping_face_blocks_water() {
        let mut cells = vec![WATER; WIDTH * HEIGHT];
        let face = [V(0., -0.05, 0.), V(0.2, 0.05, 0.), V(0., -0.05, 0.2)];
        raster(&mut cells, face, false);
        let row = HEIGHT / 2 * WIDTH + WIDTH / 2;
        assert_eq!(cells[row + 9], WATER);
        assert_eq!(cells[row + 10], STONE);
        raster(&mut cells, face.map(|p| p - V::UP), true);
        assert_eq!(cells[row + 10], STONE);
    }
}
