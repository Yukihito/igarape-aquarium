// A broad ventral insertion, as in Daley & Edgecombe (2014), fig. 17.
// Thickness, contraction and the overhanging rim are reconstruction choices.
use super::cuticle::{INSERTION_COLS as COLS, insertion};
use super::{Mesh, PI, SEGMENTS, V, body_shape, part, spine};
use crate::abi::Vertex;

const ROOT_ROWS: usize = 6;
const BLADE_ROWS: usize = 14;
const BASE_WIDTH: f32 = 0.0205;

struct Lobe {
    id: usize,
    side: f32,
    segment: usize,
    x: f32,
    scale: f32,
    tip: f32,
}

impl Lobe {
    fn new(id: usize, side: f32, segment: usize) -> Self {
        let x = spine::station(segment);
        let scale = body_shape(x);
        let f = segment as f32 / (SEGMENTS - 1) as f32;
        let reach = 0.074 * scale.powf(0.78) * (0.61 + 0.39 * (f * PI * 1.37).sin().max(0.));
        Self {
            id,
            side,
            segment,
            x,
            scale,
            tip: 0.019 * scale + reach,
        }
    }

    // Common boundary for both sides of the muscle and the translucent
    // blade. The free blade fans out beyond the width of one segment.
    fn edge(&self, u: f32) -> V {
        let x = self.x - 0.003 * self.scale + (0.5 - u) * BASE_WIDTH;
        // Allow for the swept-back rim: the leading corner sits against
        // a broader part of the trunk, especially near the tail.
        let clearance = 0.042 * body_shape(x + 0.008) + 0.0015;
        V(
            x,
            (-0.008 - 0.0035 * u + 0.002 * (PI * u).sin()) * self.scale,
            self.side * (clearance + 0.004 * self.scale * (PI * u).sin()),
        )
    }

    fn membrane_normal(&self, u: f32) -> V {
        V((0.5 - u) * 0.41, 1., -self.side * 0.12).unit()
    }

    fn vertex(&self, p: V, n: V, u: f32, v: f32, muscle: bool) -> Vertex {
        let skin = part(self.id, if muscle { 31 } else { 32 }, V(0.76, 0.7, 0.58));
        // Compliance grows outwards from a stationary insertion. Make the
        // shortest lobes beat through a smaller arc than the long midbody ones.
        let motion = v * (0.36 + 0.64 * v) * (self.tip / 0.071).min(1.);
        let mut vertex = skin.v(p, n, u, v, motion);
        vertex.jaw_gill = spine::bind(self.id, p.0 + (self.x - p.0) * v);
        vertex
    }

    fn root(&self, col: usize, row: usize, upper: bool) -> Vertex {
        let u = col as f32 / COLS as f32;
        let t = row as f32 / ROOT_ROWS as f32;
        let start = insertion(self.segment, self.side, col, upper);
        let face = if upper { 1. } else { -1. };
        let belly = (0.0002 + 0.0019 * (PI * u).sin()) * self.scale;
        let arch = V(0., face * belly, 0.);
        let end = self.edge(u);
        let p = start.lerp(end, t) + arch * (6.75 * t * (1. - t).powi(2));
        let tangent = end - start + arch * (6.75 * (1. - t) * (1. - 3. * t));
        let n = V((u - 0.5) * -0.58, face, -face * tangent.1 / tangent.2).unit();
        let n = if upper {
            n.lerp(self.membrane_normal(u), t * t).unit()
        } else {
            n
        };
        self.vertex(p, n, u, t * 0.25, true)
    }

    fn blade(&self, u: f32, t: f32) -> Vertex {
        let width = BASE_WIDTH + 0.014 * (1. - (1. - t).powi(7));
        let width = width * (1. - (t * 0.99).powi(4)).sqrt();
        let mut p = self.edge(u);
        p.0 += (0.5 - u) * (width - BASE_WIDTH) - t * (0.005 + t * (0.019 - 0.003 * self.scale));
        p.1 += t * (0.012 - 0.003 * u) * self.scale;
        p.2 += t * (self.side * self.tip - p.2);
        let n = self.membrane_normal(u);
        self.vertex(p, n, u, 0.25 + 0.75 * t, false)
    }
}

pub(super) fn muscles(mesh: &mut Mesh, id: usize) {
    for side in [-1., 1.] {
        for j in 0..SEGMENTS {
            let lobe = Lobe::new(id, side, j);
            let base = mesh.vertices.len() as u32;
            for upper in [true, false] {
                mesh.grid(COLS, ROOT_ROWS, |i, r| lobe.root(i, r, upper));
            }
            // Close both margins with the same moving vertices. Adjacent
            // lobes part on the outside of a turn.
            let stride = (COLS + 1) as u32;
            let bottom = stride * (ROOT_ROWS + 1) as u32;
            for edge in [0, COLS as u32] {
                for r in 0..ROOT_ROWS as u32 {
                    let a = base + edge + r * stride;
                    let b = a + bottom;
                    mesh.indices
                        .extend_from_slice(&[a, b, a + stride, b, b + stride, a + stride]);
                }
            }
        }
    }
}

pub(super) fn membranes(mesh: &mut Mesh, id: usize) {
    for side in [-1., 1.] {
        for j in 0..SEGMENTS {
            let lobe = Lobe::new(id, side, j);
            mesh.patch(COLS, BLADE_ROWS, |u, t| lobe.blade(u, t));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::cuticle;

    #[test]
    fn folded_blades_clear_even_the_widest_part_of_the_lip() {
        let mut shell = Mesh::default();
        cuticle::body(&mut shell, 0, V::default());
        for segment in 0..SEGMENTS {
            let lobe = Lobe::new(0, 1., segment);
            for col in 0..=COLS {
                let u = col as f32 / COLS as f32;
                let x = lobe.edge(u).0;
                let outer = shell
                    .vertices
                    .iter()
                    .filter(|v| (v.p.0 - x).abs() < 0.004)
                    .map(|v| v.p.2)
                    .fold(0.0_f32, f32::max);
                assert!(outer > 0.);
                for row in 0..=BLADE_ROWS {
                    let v = lobe.blade(u, row as f32 / BLADE_ROWS as f32);
                    // Maximum inward displacement on the return stroke in deform().
                    assert!(
                        v.p.2 * (1. - 0.12 * v.motion) > outer,
                        "segment {segment}, col {col}, row {row}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_insertion_follows_the_body_and_shares_the_moving_blade_edge() {
        let mut shell = Mesh::default();
        cuticle::body(&mut shell, 0, V::default());
        for side in [-1., 1.] {
            for j in 0..SEGMENTS {
                let lobe = Lobe::new(0, side, j);
                for col in 0..=COLS {
                    let u = col as f32 / COLS as f32;
                    let blade = lobe.blade(u, 0.);
                    assert!((lobe.root(col, ROOT_ROWS, true).n - blade.n).len() < 1e-6);
                    for upper in [true, false] {
                        let start = lobe.root(col, 0, upper);
                        assert!(shell.vertices.iter().any(|v| v.p == start.p));
                        assert_eq!(start.motion, 0.);
                        assert_eq!(start.jaw_gill, spine::bind(0, start.p.0));
                        let edge = lobe.root(col, ROOT_ROWS, upper);
                        assert_eq!(edge.p, blade.p);
                        assert_eq!(edge.motion, blade.motion);
                        assert_eq!(edge.uv, blade.uv);
                        assert_eq!(edge.jaw_gill, blade.jaw_gill);
                    }
                }
            }
        }
    }
}
