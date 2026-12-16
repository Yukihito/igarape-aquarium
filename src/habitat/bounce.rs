//! Coarse diffuse colour near the static planting and substrate. Keep this
//! in tank space so neither the camera nor another fish changes the tint.
use crate::{math::V, mesh::Mesh};

const WIDTH: usize = 23;
const HEIGHT: usize = 8;
const DEPTH: usize = 16;

#[derive(Clone, Copy, Default)]
struct Cell {
    colour: V,
    area: f32,
}

pub struct BounceLight(Vec<Cell>);

fn index(x: i32, y: i32, z: i32) -> Option<usize> {
    let (x, y, z) = ((x + 11) as usize, (y + 1) as usize, (z + 9) as usize);
    (x < WIDTH && y < HEIGHT && z < DEPTH).then(|| (z * HEIGHT + y) * WIDTH + x)
}

impl BounceLight {
    pub fn new(mesh: &Mesh) -> Self {
        let mut cells = vec![Cell::default(); WIDTH * HEIGHT * DEPTH];
        for tri in mesh.indices.chunks_exact(3) {
            let a = &mesh.vertices[tri[0] as usize];
            if a.animal >= 0. {
                continue;
            }
            // Broad tints of illuminated surfaces, weighted by triangle area
            // so that subdividing a leaf doesn't make it brighter.
            let colour = match a.material as u8 {
                0 | 10 => V(0.80, 0.73, 0.55),
                1 => V(0.32, 0.34, 0.29),
                2 => V(0.43, 0.29, 0.17),
                12 if a.tint.1 < -1.5 => V(0.69, 0.10, 0.138),
                11 => a.tint,
                12 if a.tint.1 < 0. => V(0.73, 0.14, 0.18)
                    .lerp(V(0.17, 0.49, 0.12), ((a.tint.0 - 0.22) * 2.8).clamp(0., 1.)),
                3 | 4 | 12 => V(0.25, 0.56, 0.20),
                _ => continue,
            };
            let b = mesh.vertices[tri[1] as usize].p;
            let c = mesh.vertices[tri[2] as usize].p;
            let V(x, y, z) = (a.p + b + c) / 3.;
            if let Some(i) = index(x.round() as i32, y.round() as i32, z.round() as i32) {
                let area = 0.5 * (b - a.p).cross(c - a.p).len();
                cells[i].colour = cells[i].colour + colour * area;
                cells[i].area += area;
            }
        }
        Self(cells)
    }

    // A quadratic B-spline keeps both tint and its rate of change continuous.
    // Open water supplies the remaining weight, evaluated in the shader.
    pub fn sample(&self, p: V) -> [f32; 4] {
        fn weights(x: f32) -> [(i32, f32); 3] {
            let i = x.round();
            let t = x - i;
            let i = i as i32;
            [
                (i - 1, 0.5 * (0.5 - t).powi(2)),
                (i, 0.75 - t * t),
                (i + 1, 0.5 * (0.5 + t).powi(2)),
            ]
        }
        let mut sum = V::default();
        let mut area = 0.;
        for (z, wz) in weights(p.2) {
            for (y, wy) in weights(p.1) {
                for (x, wx) in weights(p.0) {
                    if let Some(i) = index(x, y, z) {
                        let w = wx * wy * wz;
                        sum = sum + self.0[i].colour * w;
                        area += self.0[i].area * w;
                    }
                }
            }
        }
        let V(r, g, b) = sum / area.max(1e-7);
        [r, g, b, area / (area + 0.55)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    fn patch(mesh: &mut Mesh, x: f32, skin: Skin, divisions: usize) {
        mesh.patch(divisions, divisions, |u, v| {
            skin.v(V(x + u - 0.5, 0., v - 0.5), V::UP, u, v, 0.)
        });
    }

    #[test]
    fn bounce_follows_area_and_excludes_swimmers() {
        let light = |divisions| {
            let mut mesh = Mesh::default();
            patch(&mut mesh, 0., Skin::new(3, V::UP), divisions);
            let mut moving = Skin::new(2, V::UP);
            moving.animal = 0;
            patch(&mut mesh, 0., moving, 1);
            BounceLight::new(&mesh)
        };
        let coarse = light(1);
        let fine = light(8);
        let sample = coarse.sample(V::default());
        assert!(sample[1] > sample[0] && sample[1] > sample[2]);
        assert!((sample[1] - 0.56).abs() < 1e-5);
        for (a, b) in sample.into_iter().zip(fine.sample(V::default())) {
            assert!((a - b).abs() < 1e-5);
        }
        assert_eq!(coarse.sample(V(0., 3., 0.)), [0.; 4]);
    }

    #[test]
    fn blend_is_continuous_between_a_leaf_and_sand() {
        let mut mesh = Mesh::default();
        patch(&mut mesh, 0., Skin::new(3, V::UP), 2);
        patch(&mut mesh, 1., Skin::new(0, V::UP), 2);
        let light = BounceLight::new(&mesh);
        let at = |x| light.sample(V(x, 0., 0.));
        assert!(at(0.)[0] < at(0.5)[0] && at(0.5)[0] < at(1.)[0]);
        assert!(at(0.5)[3] > 0.);
        for (a, b) in at(0.4999).into_iter().zip(at(0.5001)) {
            assert!((a - b).abs() < 0.001);
        }
    }
}
