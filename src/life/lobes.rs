// A broad ventral insertion, as in Daley & Edgecombe (2014), fig. 17.
// Thickness, contraction and the overhanging rim are reconstruction choices.
use super::cuticle::{INSERTION_COLS as COLS, collar, insertion, section};
use super::{Mesh, PI, SEGMENTS, V, part, spine};
use crate::abi::Vertex;
use crate::scene::Material as Mat;

const HEAD_ROWS: usize = 10;
const ROOT_ROWS: usize = 6;
const BLADE_ROWS: usize = 14;
const BASE_WIDTH: f32 = 0.0205;

// Reconstructed planform from L1 to L13, in mm: distance to the
// midline, rearward sweep and full chord. The short anterior blades
// give way to a broad bank of overlapping lobes, then small blades
// tucked in just ahead of the fan. The margins follow figs. 2 and 3.
const BLADES: [(f32, f32, f32); SEGMENTS] = [
    (46., 12., 27.),
    (63., 16., 34.),
    (78., 20., 38.),
    (87., 24., 40.),
    (91., 26., 41.),
    (90., 27., 41.),
    (86., 27., 40.),
    (79., 26., 38.),
    (69., 24., 36.),
    (55., 21., 33.),
    (41., 17., 30.),
    (31., 14., 27.),
    (23., 11., 24.),
];

struct Lobe {
    id: usize,
    side: f32,
    segment: usize,
    x: f32,
    scale: f32,
    tip: V,
    chord: f32,
}

impl Lobe {
    fn new(id: usize, side: f32, segment: usize) -> Self {
        let x = spine::station(segment);
        let scale = section(x).0 / 0.036;
        let (reach, sweep, chord) = BLADES[segment];
        Self {
            id,
            side,
            segment,
            x,
            scale,
            tip: V(x - sweep * 0.001, 0.001 * scale, side * reach * 0.001),
            chord: chord * 0.001,
        }
    }

    // Common boundary for both sides of the muscle and the translucent
    // blade. The free blade fans out beyond the width of one segment.
    fn edge(&self, u: f32) -> V {
        let x = self.x - 0.003 * self.scale + (0.5 - u) * BASE_WIDTH;
        // Allow for the swept-back rim: the leading corner sits against
        // a broader part of the trunk, especially near the tail.
        let clearance = 1.16 * section(x + 0.008).0.max(section(x - 0.004).0) + 0.0015;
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
        let skin = part(
            self.id,
            if muscle {
                Mat::LobeRoot
            } else {
                Mat::LobeBlade
            },
            V(0.76, 0.7, 0.58),
        );
        // Compliance grows outwards from a stationary insertion. Make the
        // shortest lobes beat through a smaller arc than the long midbody ones.
        let motion = v * (0.36 + 0.64 * v) * (self.tip.2.abs() / 0.071).min(1.);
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
        // Give most of the extra chord to the convex leading edge.
        // Round both margins into one tip, with finer sampling near it.
        let t = (t * PI * 0.5).sin();
        let cap = (1. - t.powi(3)).sqrt();
        let width = (self.chord + (BASE_WIDTH - self.chord) * (1. - t).powi(6)) * cap;
        let extra = width - BASE_WIDTH * (1. - t);
        let mut p = self.edge(u).lerp(self.tip, t);
        p.0 += (0.5 + 0.24 * cap - u) * extra;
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

// Probable H1–H3 in fig. 5.2. Short vanes under the eye stalks,
// with a much smaller excursion than the propulsive trunk blades.
fn head_flap(id: usize, side: f32, j: usize, col: usize, row: usize) -> Vertex {
    let u = col as f32 * 0.5;
    let t = (row as f32 * PI / (2 * HEAD_ROWS) as f32).sin();
    let start = collar(2 * j + col, side);
    let (x, reach) = [(0.122, 0.033), (0.114, 0.036), (0.104, 0.041)][j];
    let mut p = start.lerp(V(x, -0.005, side * reach), t);
    p.0 += (0.72 - u) * 0.013 * t * (1. - t * t).sqrt();
    let n = V(0.15 * (0.5 - u), 1., -side * 0.22).unit();
    let skin = part(id, Mat::LobeBlade, V(0.76, 0.7, 0.58));
    let mut vertex = skin.v(p, n, u, t, t * t * (0.09 + 0.045 * j as f32));
    vertex.jaw_gill = spine::bind(id, p.0);
    vertex
}

pub(super) fn membranes(mesh: &mut Mesh, id: usize) {
    for side in [-1., 1.] {
        for j in 0..3 {
            mesh.grid(2, HEAD_ROWS, |col, row| head_flap(id, side, j, col, row));
        }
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
    fn small_flaps_share_the_collar_up_to_the_first_trunk_insertion() {
        for side in [-1., 1.] {
            let first = Lobe::new(0, side, 0);
            let mut reach = 0.;
            for j in 0..3 {
                for col in 0..=2 {
                    let v = head_flap(0, side, j, col, 0);
                    assert_eq!(v.p, collar(2 * j + col, side));
                    assert_eq!(v.motion, 0.);
                    assert_eq!(v.jaw_gill, spine::bind(0, v.p.0));
                }
                let tip = head_flap(0, side, j, 1, HEAD_ROWS);
                assert!(tip.p.2.abs() > reach && tip.p.2.abs() < first.tip.2.abs());
                reach = tip.p.2.abs();
            }
            assert_eq!(collar(6, side), first.root(0, 0, true).p);
        }
    }

    #[test]
    fn blades_keep_their_winding_until_the_rounded_tip() {
        for j in 0..SEGMENTS {
            let lobe = Lobe::new(0, 1., j);
            let point = |col: usize, row: usize| {
                lobe.blade(col as f32 / COLS as f32, row as f32 / BLADE_ROWS as f32)
                    .p
            };
            for col in 0..COLS {
                assert_eq!(point(col, BLADE_ROWS), lobe.tip);
                for row in 0..BLADE_ROWS {
                    let a = point(col, row);
                    let b = point(col + 1, row);
                    let c = point(col, row + 1);
                    let d = point(col + 1, row + 1);
                    assert!((b - a).cross(c - a).1 > 0., "L{}, {col} {row}", j + 1);
                    assert!((d - b).cross(c - b).1 >= 0., "L{}, {col} {row}", j + 1);
                }
            }
        }
    }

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
                    // The first recovery from sand cups the rim more
                    // than an ordinary return stroke (0.12 * 1.10).
                    let inward = (1. - 0.19 * v.motion) * (1. - 0.14 * v.motion.powi(2));
                    assert!(
                        v.p.2 * inward > outer,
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
