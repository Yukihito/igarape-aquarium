//! Diffuse skylight under the planting. The moving shadow map still handles
//! direct light. Here the resting canopy filters a broad source once at load.
use super::{Mesh, V};
use crate::abi::{CANOPY_X as X, CANOPY_Y as Y, CANOPY_Z as Z};

const SLICE: usize = X * Z;
const SCALE: f32 = 8.; // cells per tank unit, matching the tank bounds in Metal

// Use surface area rather than a count of triangles. Spread each contribution
// over neighbouring cells so small leaves don't turn into solid blocks.
fn deposit(density: &mut [f32], p: V, area: f32) {
    let V(x, y, z) = (p + V(11., 1.5, 9.)) * SCALE - V(0.5, 0.5, 0.5);
    fn pair(v: f32) -> [(usize, f32); 2] {
        // Convert after flooring so weights outside the grid fail the bounds check.
        let lo = v.floor() as i32;
        let f = v - lo as f32;
        [(lo as usize, 1. - f), ((lo + 1) as usize, f)]
    }
    for (j, b) in pair(y) {
        for (k, c) in pair(z) {
            for (i, a) in pair(x) {
                if i < X && j < Y && k < Z {
                    density[j * SLICE + k * X + i] += a * b * c * area;
                }
            }
        }
    }
}

// X and Z form each horizontal slice. Descend one layer at a time,
// spreading transmitted light sideways through openings in the canopy.
pub fn bake(mesh: &Mesh) -> Vec<u8> {
    let mut density = vec![0.; SLICE * Y];
    for tri in mesh.indices.chunks_exact(3) {
        let v = mesh.vertices[tri[0] as usize];
        if v.animal >= 0. {
            continue;
        }
        let opacity = match v.material as u8 {
            1 | 2 => 2.6,
            3 | 4 | 11 | 12 => 0.91,
            _ => continue,
        };
        let [a, b, c] = [
            v.p,
            mesh.vertices[tri[1] as usize].p,
            mesh.vertices[tri[2] as usize].p,
        ];
        let cross = (b - a).cross(c - a);
        // A standing blade still intercepts oblique rays from the panel.
        let area = 0.5 * (0.65 * cross.1.abs() + 0.35 * cross.len()) * SCALE * SCALE;
        let weight = opacity * area / 3.;
        for mid in [(a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5] {
            deposit(&mut density, mid, weight);
        }
    }
    let mut result = vec![255; SLICE * Y];
    let mut above = vec![1.; SLICE];
    let mut below = above.clone();
    for y in (0..Y).rev() {
        for z in 1..Z - 1 {
            for x in 1..X - 1 {
                let i = z * X + x;
                let index = y * SLICE + i;
                let incoming = 0.36 * above[i]
                    + 0.16 * (above[i - X] + above[i + X] + above[i - 1] + above[i + 1]);
                result[index] = (incoming * 255. + 0.5) as u8;
                below[i] = incoming * (-density[index]).exp();
            }
        }
        std::mem::swap(&mut above, &mut below);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    fn sheet(mesh: &mut Mesh, skin: Skin, y: f32, steps: usize) {
        mesh.patch(steps, steps, |u, v| {
            skin.v(V(2. * u - 1., y, 2. * v - 1.), V::UP, u, v, 0.)
        });
    }

    #[test]
    fn light_falls_below_each_layer_and_spreads_past_the_edge() {
        let mut mesh = Mesh::default();
        let leaf = Skin::new(3, V::UP);
        sheet(&mut mesh, leaf, 2., 16);
        sheet(&mut mesh, leaf, 1., 16);
        let map = bake(&mesh);
        let at = |x: usize, y: usize| map[(12 + y) * SLICE + 72 * X + 88 + x];
        assert_eq!(at(0, 20), 255);
        assert!((90..115).contains(&at(0, 12)));
        assert!(at(0, 4) < at(0, 12));
        assert!(at(0, 4) < at(8, 4) && at(8, 4) < at(16, 4));
        assert_eq!(at(24, 4), 255);
    }

    #[test]
    fn attenuation_depends_on_material_and_area_excluding_moving_meshes() {
        let sample = |skin, steps| {
            let mut mesh = Mesh::default();
            sheet(&mut mesh, skin, 1., steps);
            bake(&mesh)[16 * SLICE + 72 * X + 88]
        };
        let leaf = Skin::new(12, V::UP);
        let wood = Skin::new(2, V::UP);
        assert!(sample(wood, 16) < sample(leaf, 16));
        assert!(sample(leaf, 16).abs_diff(sample(leaf, 32)) <= 1);
        assert_eq!(sample(Skin { animal: 0, ..wood }, 16), 255);
    }
}
