//! A vertical probe against the same static triangles that Metal draws.
//! The grid is a broad phase only. Narrow chips keep their actual edges.
use super::{Mesh, V, sand_height};

const CELL: f32 = 0.1;
const WIDTH: usize = 220;
const HEIGHT: usize = 150;

fn cell(x: f32, z: f32) -> (usize, usize) {
    (
        (((x + 11.) / CELL) as usize).min(WIDTH - 1),
        (((z + 9.) / CELL) as usize).min(HEIGHT - 1),
    )
}

struct Face {
    a: V,
    u: V,
    v: V,
    inverse: f32,
}

pub struct Floor {
    bins: Vec<Vec<u32>>,
    faces: Vec<Face>,
}

impl Floor {
    pub fn new(mesh: &Mesh) -> Self {
        let mut bins = vec![Vec::new(); WIDTH * HEIGHT];
        let mut faces = Vec::new();
        for tri in mesh.indices[mesh.floor_detail.clone()].chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].p);
            let (u, v) = (b - a, c - a);
            let det = u.0 * v.2 - u.2 * v.0;
            if det.abs() < 1e-10 {
                continue;
            }
            let (x0, z0) = cell(a.0.min(b.0).min(c.0), a.2.min(b.2).min(c.2));
            let (x1, z1) = cell(a.0.max(b.0).max(c.0), a.2.max(b.2).max(c.2));
            for z in z0..=z1 {
                for x in x0..=x1 {
                    bins[z * WIDTH + x].push(faces.len() as u32);
                }
            }
            faces.push(Face {
                a,
                u,
                v,
                inverse: det.recip(),
            });
        }
        Self { bins, faces }
    }
    pub fn height(&self, p: V) -> f32 {
        let (x, z) = cell(p.0, p.2);
        let mut top = sand_height(p.0, p.2);
        for &id in &self.bins[z * WIDTH + x] {
            let Face { a, u, v, inverse } = self.faces[id as usize];
            let d = p - a;
            let s = (d.0 * v.2 - d.2 * v.0) * inverse;
            let t = (u.0 * d.2 - u.2 * d.0) * inverse;
            if s >= -1e-5 && t >= -1e-5 && s + t <= 1.00001 {
                top = top.max(a.1 + s * u.1 + t * v.1);
            }
        }
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    #[test]
    fn probes_resolve_the_top_face_and_ignore_an_overhead_branch() {
        let mut mesh = Mesh::default();
        let skin = Skin::new(2, V::default());
        for y in [0., 0.1, 0.6] {
            let i = mesh.vertices.len() as u32;
            for p in [V(0., y, 0.), V(0.4, y + 0.2, 0.), V(0., y, 0.4)] {
                mesh.vertices.push(skin.v(p, V::UP, 0., 0., 0.));
            }
            mesh.indices.extend([i, i + 1, i + 2]);
        }
        mesh.floor_detail = 0..6;
        let floor = Floor::new(&mesh);
        assert!((floor.height(V(0.1, 0., 0.1)) - 0.15).abs() < 1e-6);
        assert!((floor.height(V(0.2, 0., 0.2)) - 0.20).abs() < 1e-6);
        assert_eq!(floor.height(V(0.21, 0., 0.2)), sand_height(0.21, 0.2));
    }
}
