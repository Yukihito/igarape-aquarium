//! The opaque cornea and translucent peduncle are drawn in separate passes.
//! Both end on exactly the same scalloped rim; no black globe inside the stalk.
use super::{EYE, Mesh, Skin, TAU, V};

const SIDES: usize = 40;
const RINGS: usize = 18;

pub(super) struct Eye {
    center: V,
    root: V,
    axis: V,
    up: V,
    lateral: V,
}

impl Eye {
    pub(super) fn new(side: f32) -> Self {
        let axis = V(0.73, 0.36, side * 0.59).unit();
        let lateral = axis.cross(V::UP).unit();
        Self {
            center: V(EYE.0, EYE.1, side * EYE.2),
            root: V(0.263, 0.261, side * 0.034),
            axis,
            up: lateral.cross(axis),
            lateral,
        }
    }

    // t runs from the socket to the exposed pole. Compress the proximal
    // part only, keeping the outer dome round enough to catch the light.
    fn dome(&self, t: f32, v: f32) -> V {
        let (s, c) = (TAU * v).sin_cos();
        let angle = (2.19 + 0.117 * s + 0.074 * (c * c - s * s)) * (1. - t);
        let (r, z) = angle.sin_cos();
        let depth = 0.0182 * z * (1. + 0.24 * z.min(0.));
        self.center + self.axis * depth + (self.up * (0.0171 * s) + self.lateral * (0.0186 * c)) * r
    }

    fn socket(&self, t: f32, v: f32) -> V {
        let (s, c) = (TAU * v).sin_cos();
        let radial = self.up * s + self.lateral * c;
        let rim = self.dome(0., v);
        // A waist behind the eye, then a flared shoulder rolling inward to
        // the corneal margin. The lower lip of the cup reaches farther forward.
        let base = self.root + self.up * (0.016 * s) + self.lateral * (0.014 * c);
        let neck = self.root.lerp(self.center, 0.42) + V::UP * 0.005 + radial * 0.009;
        let lip = rim + radial * (0.0026 - 0.0004 * s) - self.axis * 0.0016;
        if t == 1. {
            rim
        } else if t < 0.8 {
            let u = t / 0.8;
            let shoulder = lip - self.axis * 0.008;
            let a = base.lerp(neck, u);
            let b = neck.lerp(shoulder, u);
            let c = shoulder.lerp(lip, u);
            a.lerp(b, u).lerp(b.lerp(c, u), u)
        } else {
            let u = (t - 0.8) * 5.;
            let turn = lip + self.axis * 0.0021;
            lip.lerp(turn, u).lerp(turn.lerp(rim, u), u)
        }
    }

    pub(super) fn stalk(&self, mesh: &mut Mesh, skin: Skin) {
        mesh.grid(20, SIDES, |i, j| {
            let t = i as f32 / 20.;
            let v = (j % SIDES) as f32 / SIDES as f32;
            let p = self.socket(t, v);
            let n = normal(|t, v| self.socket(t, v), t, v);
            skin.v(p, n, t, v, 0.014 + 0.004 * t * t)
        });
    }

    pub(super) fn cornea(&self, mesh: &mut Mesh, skin: Skin) {
        let first = mesh.vertices.len() as u32;
        mesh.grid(RINGS - 1, SIDES, |i, j| {
            let t = i as f32 / RINGS as f32;
            let v = (j % SIDES) as f32 / SIDES as f32;
            skin.v(
                self.dome(t, v),
                normal(|t, v| self.dome(t, v), t, v),
                t,
                v,
                0.,
            )
        });
        let pole = mesh.vertices.len() as u32;
        mesh.vertices
            .push(skin.v(self.dome(1., 0.), self.axis, 1., 0., 0.));
        for j in 0..SIDES as u32 {
            let a = first + (j + 1) * RINGS as u32 - 1;
            mesh.indices.extend([a, pole, a + RINGS as u32]);
        }
    }
}

fn normal(point: impl Fn(f32, f32) -> V, t: f32, v: f32) -> V {
    let d = 0.003;
    let along = point((t + d).min(1.), v) - point((t - d).max(0.), v);
    let around = point(t, v + d) - point(t, v - d);
    along.unit().cross(around.unit()).unit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shrimp::{COMPOUND_EYE, EYESTALK};

    #[test]
    fn both_passes_share_the_margin_without_a_buried_globe() {
        for side in [-1., 1.] {
            let eye = Eye::new(side);
            let mut dome = Mesh::default();
            let mut stalk = Mesh::default();
            eye.cornea(&mut dome, Skin::new(COMPOUND_EYE, V::default()));
            eye.stalk(&mut stalk, Skin::new(EYESTALK, V::default()));
            let rim = |mesh: &Mesh, t: f32| {
                mesh.vertices
                    .iter()
                    .filter(|v| v.uv[0] == t)
                    .map(|v| v.p)
                    .collect::<Vec<_>>()
            };
            let margin = rim(&dome, 0.);
            assert_eq!(margin.len(), SIDES + 1);
            assert_eq!(margin, rim(&stalk, 1.));
            for ring in dome.vertices.chunks_exact(RINGS) {
                let mut previous = f32::NEG_INFINITY;
                for v in ring {
                    let depth = (v.p - eye.center).dot(eye.axis);
                    assert!(
                        depth > -0.012 && depth > previous,
                        "depth {depth} after {previous}"
                    );
                    previous = depth;
                }
            }
            for mesh in [&dome, &stalk] {
                for tri in mesh.indices.chunks_exact(3) {
                    let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
                    let normal = (b.p - a.p).cross(c.p - a.p);
                    assert!(normal.dot(a.n + b.n + c.n) > 0.);
                    assert!((a.n.len() - 1.).abs() < 1e-5);
                }
            }
        }
    }
}
