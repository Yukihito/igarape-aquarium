//! Sparse height queries against the actual aggregate and grit triangles.
//! The pavement itself is already sampled on its render grid by height().
use super::{Mesh, V};
use std::collections::HashMap;

type Cell = (i32, i32);
fn cell(p: V) -> Cell {
    ((p.0 * 25.).floor() as i32, (p.2 * 25.).floor() as i32)
}

#[derive(Default)]
pub struct Stones(HashMap<Cell, Vec<[V; 3]>>);

impl Stones {
    pub(super) fn index(mesh: &Mesh, start: usize) -> Self {
        let mut stones = Self::default();
        for face in mesh.indices[start..].chunks_exact(3) {
            let points = [0, 1, 2].map(|i| mesh.vertices[face[i] as usize].p);
            if points.iter().all(|p| p.1 > 0.) {
                continue;
            }
            let [(a, b), (c, d), (e, f)] = points.map(cell);
            for x in a.min(c).min(e)..=a.max(c).max(e) {
                for z in b.min(d).min(f)..=b.max(d).max(f) {
                    stones.0.entry((x, z)).or_default().push(points);
                }
            }
        }
        stones
    }

    pub fn top(&self, p: V) -> Option<f32> {
        let mut top = None;
        for &[a, b, c] in self.0.get(&cell(p))? {
            let (u, v, q) = (b - a, c - a, p - a);
            let area = u.cross(v).1;
            if area.abs() < 1e-10 {
                continue;
            }
            let s = q.cross(v).1 / area;
            let t = u.cross(q).1 / area;
            if s >= 0. && t >= 0. && s + t <= 1. {
                let y = a.1 + s * u.1 + t * v.1;
                top = Some(top.map_or(y, |h: f32| h.max(y)));
            }
        }
        top
    }
}
