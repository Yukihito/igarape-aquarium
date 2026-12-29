// Once at scene construction, prune the branches that grow into the sagging
// span. Distances here are art direction in metres, not utility specifications.
use super::super::poles;
use super::{Grain, Mesh, Rng, Skin, Spray, TAU, V, route, wood};
use crate::scene::Material as Mat;

struct Wire {
    a: V,
    delta: V,
    projection: V,
    radius: f32,
}

pub(super) struct Pruner {
    wires: Vec<Wire>,
    rng: Rng,
}

impl Pruner {
    pub fn new() -> Self {
        let wires = poles::woodland_span()
            .map(|(a, b, radius)| {
                let delta = b - a;
                Wire {
                    a,
                    delta,
                    projection: delta / delta.dot(delta),
                    radius,
                }
            })
            .collect();
        Self {
            wires,
            rng: Rng::new(31915),
        }
    }

    // Return the clearance up to 'limit'. Far pieces need no projection.
    fn clearance(&self, p: V, limit: f32) -> f32 {
        self.world_clearance(route::Section::at(p.2).point(p), limit)
    }

    fn world_clearance(&self, p: V, limit: f32) -> f32 {
        let mut gap = limit;
        for line in &self.wires {
            if p.2 < line.a.2 - gap - line.radius
                || p.2 > line.a.2 + line.delta.2 + gap + line.radius
            {
                continue;
            }
            let q = p - line.a;
            let t = q.dot(line.projection).clamp(0., 1.);
            gap = gap.min((q - line.delta * t).len() - line.radius);
        }
        gap
    }

    // False means the distal part and all its child forks are gone.
    pub fn limb(
        &mut self,
        m: &mut Mesh,
        bark: Skin,
        [a, b]: [V; 2],
        [r, end]: [f32; 2],
        grain: Grain,
    ) -> bool {
        let margin = if r < 0.021 {
            0.36
        } else {
            0.58 + 0.1 * (a.2 * 3.1).sin()
        };
        let steps = ((b - a).len() / 0.055).ceil().max(1.) as usize;
        for j in 0..=steps {
            let t = j as f32 / steps as f32;
            let tip = a.lerp(b, t);
            let width = r + (end - r) * t;
            if self.clearance(tip, 1.) >= margin + width {
                continue;
            }
            if (tip - a).len() > width * 1.5 {
                if width > 0.021 {
                    let axis = (b - a).unit();
                    wood(m, bark, a, tip - axis * (width * 0.42), r, width, grain);
                    self.scar(m, bark, tip, axis, width);
                } else {
                    wood(m, bark, a, tip, r, width, grain);
                }
            }
            return false;
        }
        wood(m, bark, a, b, r, end, grain);
        true
    }

    pub fn old_fork(&mut self, m: &mut Mesh, bark: Skin, base: V, r: f32) {
        let dir = V(1., 0.16, 0.74 * (base.2 * 1.4).sin()).unit();
        let end = base + dir * (r * 2.75);
        if self.clearance(base, 1.) < r * 4. + 0.33 {
            return;
        }
        wood(
            m,
            bark,
            base,
            end - dir * (r * 0.28),
            r * 0.92,
            r * 0.7,
            Grain::Along,
        );
        self.scar(m, bark, end, dir, r * 0.7);
    }

    fn scar(&mut self, m: &mut Mesh, bark: Skin, tip: V, axis: V, r: f32) {
        // Rounded wound wood has rolled unevenly over the old saw cut.
        let side = axis
            .cross(if axis.1.abs() < 0.94 {
                V::UP
            } else {
                V(0., 0., 1.)
            })
            .unit();
        let other = axis.cross(side);
        let phase = self.rng.range(0., TAU);
        let cut_face = Mat::CutWood.skin(V(0.61, 0.47, 0.335) * self.rng.range(0.81, 1.06));
        let profile = [
            (0.84, -1.02),
            (1.16, -0.42),
            (1.19, 0.01),
            (1.04, 0.25),
            (0.78, 0.28),
            (0.68, 0.11),
            (0., 0.07),
        ];
        m.grid(20, profile.len() - 1, |i, j| {
            let a = TAU * i as f32 / 20.;
            let out = side * a.cos() + other * a.sin();
            let (radius, h) = profile[j];
            let rim =
                radius * (1. + 0.059 * (a * 3. + phase).sin() + 0.036 * (a * 5. - phase).cos());
            let tilt = (out.1 * 0.48 - out.0 * 0.25) * rim;
            let p = tip + (out * rim + axis * (h + tilt)) * r;
            let n = match j {
                0..=2 => out,
                3 => (out + axis).unit(),
                4 => (axis - out * 0.47).unit(),
                _ => (axis + V(0.25, -0.48, 0.)).unit(),
            };
            cut_face.v(p, n, radius * a.cos(), radius * a.sin(), 0.)
        });

        // New shoots emerge below the collar. Some turn towards the line,
        // others out into the light. Stop them before their leaves touch.
        for i in 0..self.rng.range(2., 4.99) as usize {
            let angle = phase + i as f32 * 2.4;
            let radial = side * angle.cos() + other * angle.sin();
            let a = tip + (radial * 0.74 - axis * 1.14) * r;
            let len = self.rng.range(0.23, 0.55);
            let elbow = a + (radial + V::UP * 0.48) * len * 0.45;
            let b = elbow + (radial * 0.35 + V::UP) * len * 0.55;
            let twig = Mat::Bark.skin(bark.tint * 1.17);
            for (root, point, width) in [(a, elbow, 0.008), (elbow, b, 0.005)] {
                if self.clearance(point, 1.) < 0.30 {
                    break;
                }
                wood(m, twig, root, point, width, width * 0.55, Grain::Along);
                self.young_leaves(m, root, point, angle);
            }
        }
    }

    // These small shoots are often viewed edge-on against the sky. Fold
    // each leaf about its midrib rather than shrinking a full canopy spray.
    fn young_leaves(&mut self, m: &mut Mesh, root: V, point: V, angle: f32) {
        let axis = (point - root).unit();
        for i in 0..5 {
            let t = 0.23 + 0.19 * i as f32;
            let p = root.lerp(point, t);
            let (sn, cs) = (angle + 2.4 * i as f32).sin_cos();
            let dir = (V(cs, self.rng.range(-0.24, 0.4), sn) + axis * 0.63).unit();
            let side = dir.cross(V::UP).unit();
            let length = self.rng.range(0.066, 0.115);
            let leaf = Mat::ShootLeaf.skin(V(0.49, 0.627, 0.21) * self.rng.range(0.82, 1.15));
            let anchor = super::wind_anchor(p);
            m.patch(2, 8, |u, v| {
                let x = 2. * u - 1.;
                let w = (v * std::f32::consts::PI).sin().max(0.) * (0.15 + 0.13 * v);
                let arc = 0.36 * v * (1. - v) + 0.26 * w * x.abs();
                let n = (side.cross(dir) + dir * (0.72 * v - 0.36) - side * (0.26 * x)).unit();
                let mut vertex = leaf.v(
                    p + (dir * v + side * (x * w) + V::UP * arc) * length,
                    n,
                    u,
                    v,
                    v,
                );
                vertex.jaw_gill = anchor;
                vertex
            });
        }
    }

    pub fn fit(&self, spray: &mut Spray) {
        // A sphere enclosing both bent leaf cards, with room for their
        // maximum Metal wind offset (30 mm for woody sprays).
        for _ in 0..5 {
            let radius = (0.5 * spray.stem.len()).hypot(0.52 * spray.width);
            let center = spray.base + spray.stem * 0.5;
            let gap = self.clearance(center, 2.);
            if gap >= radius + 0.18 {
                return;
            }
            spray.stem = spray.stem * 0.72;
            spray.width *= 0.72;
        }
        spray.width = 0.;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Distance to a union of wire capsules is 1-Lipschitz. A sphere
    // enclosing the triangle bounds its entire surface, not just its corners.
    fn verify(wires: &Pruner, tri: [V; 3], depth: u8) {
        let [a, b, c] = tri;
        let center = (a + b + c) / 3.;
        let radius = tri
            .map(|p| (p - center).len())
            .into_iter()
            .fold(0., f32::max);
        let gap = wires.world_clearance(center, radius + 0.3);
        // Include even transparent texels, plus a full wind excursion.
        if gap - radius > 0.12 + 0.031 {
            return;
        }
        assert!(depth > 0, "canopy too near cable at {center:?}, gap {gap}");
        let (x, y, z) = (a.lerp(b, 0.5), b.lerp(c, 0.5), c.lerp(a, 0.5));
        for part in [[a, x, z], [x, b, y], [z, y, c], [x, y, z]] {
            verify(wires, part, depth - 1);
        }
    }

    #[test]
    fn trees_clear_the_wires_even_at_full_sway() {
        let mut m = Mesh::default();
        super::super::woodland(&mut m);
        let wires = Pruner::new();
        assert!(m.vertices.iter().any(|v| v.material == Mat::CutWood.raw()));
        assert!(
            m.vertices
                .iter()
                .any(|v| v.material == Mat::ShootLeaf.raw())
        );
        for indices in m.indices.chunks_exact(3) {
            let points = [0, 1, 2].map(|i| m.vertices[indices[i] as usize].p);
            if points.iter().any(|p| p.1 > 4. && p.0 < 0.) {
                verify(&wires, points, 6);
            }
        }
    }
}
