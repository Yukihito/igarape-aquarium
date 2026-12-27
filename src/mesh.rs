use crate::math::V;
use std::f32::consts::TAU;

pub use crate::abi::{Pose, Vertex};
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    // The bare substrate is drawn alone to measure the gap below each caster.
    pub sand_end: usize,
    // Index span of relief that can support a foot or a sinking grain.
    pub floor_detail: std::ops::Range<usize>,
}
#[derive(Clone, Copy)]
pub struct Skin {
    pub mat: u8,
    pub animal: i16,
    pub tint: V,
}
impl Skin {
    pub fn new(mat: u8, tint: V) -> Self {
        Self {
            mat,
            animal: -1,
            tint,
        }
    }
    pub fn v(self, p: V, n: V, u: f32, v: f32, motion: f32) -> Vertex {
        Vertex {
            p,
            n,
            uv: [u, v],
            material: self.mat as f32,
            animal: self.animal as f32,
            tint: self.tint,
            motion,
            jaw_gill: [0.; 2],
        }
    }
}
impl Mesh {
    // Keep the original order and depth writes from the first translucent
    // triangle onward (angelfish pelvic rays and shrimp tail fans).
    pub fn opaque_prefix(&self) -> usize {
        self.indices
            .chunks_exact(3)
            .take_while(|face| {
                let material = self.vertices[face[0] as usize].material;
                matches!(material as u8, 0..=7 | 9..=12)
            })
            .count()
            * 3
    }

    // Reuse the actual animated vertices in the water mirror. Only the upper
    // planting, branches, moving fish and falling food resolve in the ripples.
    pub fn append_reflections(&mut self) -> usize {
        let start = self.indices.len();
        for i in (0..start).step_by(3) {
            let tri = &self.indices[i..i + 3];
            let v = &self.vertices[tri[0] as usize];
            let visible = match v.material as u8 {
                1..=4 | 11 | 12 => tri.iter().any(|&j| self.vertices[j as usize].p.1 > 1.2),
                5..=7 | 20 => true,
                _ => false,
            };
            if visible {
                self.indices.extend_from_within(i..i + 3);
            }
        }
        start
    }

    // A patch has independent vertices at UV seams and may be double sided.
    pub fn patch(&mut self, cols: usize, rows: usize, mut vertex: impl FnMut(f32, f32) -> Vertex) {
        self.grid(cols, rows, |i, j| {
            vertex(i as f32 / cols as f32, j as f32 / rows as f32)
        });
    }
    pub fn grid(&mut self, cols: usize, rows: usize, vertex: impl FnMut(usize, usize) -> Vertex) {
        self.grid_where(cols, rows, vertex, |_, _| true);
    }
    // Keep the regular vertex indexing when another surface continues
    // through an opening in the grid.
    pub fn grid_where(
        &mut self,
        cols: usize,
        rows: usize,
        mut vertex: impl FnMut(usize, usize) -> Vertex,
        face: impl Fn(usize, usize) -> bool,
    ) {
        let base = self.vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                self.vertices.push(vertex(i, j));
            }
        }
        let stride = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                if !face(i as usize, j as usize) {
                    continue;
                }
                let a = base + j * stride + i;
                self.indices.extend_from_slice(&[
                    a,
                    a + 1,
                    a + stride,
                    a + 1,
                    a + stride + 1,
                    a + stride,
                ]);
            }
        }
    }
    pub fn ellipsoid(&mut self, c: V, r: V, skin: Skin, detail: usize) {
        self.patch(detail, detail / 2, |u, v| {
            let (s, k) = (u * TAU).sin_cos();
            let (y, h) = ((v - 0.5) * std::f32::consts::PI).sin_cos();
            let d = V(h * k, y, h * s);
            skin.v(
                c + V(d.0 * r.0, d.1 * r.1, d.2 * r.2),
                V(d.0 / r.0, d.1 / r.1, d.2 / r.2).unit(),
                u,
                v,
                0.,
            )
        });
    }
}
