use crate::math::V;
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub center: [f32; 4],
    pub attitude: [f32; 4],
    // Local-space jaw excursion and gill lift. Metal reads poses in float4 lanes.
    pub breathing: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub p: V,
    pub n: V,
    pub uv: [f32; 2],
    pub material: f32,
    pub animal: f32,
    pub tint: V,
    pub motion: f32,
    pub jaw_gill: [f32; 2],
}
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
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
    // A patch has independent vertices at UV seams and may be double sided.
    pub fn patch(&mut self, cols: usize, rows: usize, mut vertex: impl FnMut(f32, f32) -> Vertex) {
        let base = self.vertices.len() as u32;
        for j in 0..=rows {
            for i in 0..=cols {
                self.vertices
                    .push(vertex(i as f32 / cols as f32, j as f32 / rows as f32));
            }
        }
        let stride = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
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
