//! Bake a measure of shelter from the actual rock faces, before adding
//! vegetation. The changing shadows of leaves and fish affect illumination,
//! never the position of deposits on the rock.
use super::{Mesh, V, sand_height};

const STEP: f32 = 0.05;

#[derive(Default)]
pub(crate) struct Relief {
    origin: V,
    width: usize,
    highest: f32,
    heights: Vec<f32>,
}

impl Relief {
    fn at(&self, p: V) -> usize {
        let d = (p - self.origin) / STEP;
        d.2.round() as usize * self.width + d.0.round() as usize
    }

    fn new(mesh: &Mesh, start: usize, first_index: usize) -> Self {
        Self::projected(mesh, start, first_index, |p| p)
    }

    // A sheared projection also lets the planting measure cover along
    // the lamp direction, using exactly the same triangle sampler.
    pub(super) fn projected(
        mesh: &Mesh,
        start: usize,
        first_index: usize,
        project: impl Fn(V) -> V,
    ) -> Self {
        let mut lo = project(mesh.vertices[start].p);
        let mut hi = lo;
        for v in &mesh.vertices[start..] {
            let p = project(v.p);
            hi.1 = hi.1.max(p.1);
            lo.0 = lo.0.min(p.0);
            lo.2 = lo.2.min(p.2);
            hi.0 = hi.0.max(p.0);
            hi.2 = hi.2.max(p.2);
        }
        let extent = (hi - lo) / STEP;
        let width = extent.0.ceil() as usize + 1;
        let mut relief = Self {
            origin: lo,
            width,
            highest: hi.1,
            heights: vec![f32::NEG_INFINITY; width * (extent.2.ceil() as usize + 1)],
        };
        // Sample the triangles from above. Vertex samples alone would miss
        // broad faces on the largest boulders.
        for tri in mesh.indices[first_index..].chunks_exact(3) {
            if mesh.vertices[tri[0] as usize].material == super::GRAVEL_MATERIAL as f32 {
                continue;
            }
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| project(mesh.vertices[i as usize].p));
            super::sample_xz([a, b, c], STEP * 0.5, |p| {
                let k = relief.at(p);
                relief.heights[k] = relief.heights[k].max(p.1);
            });
        }
        relief
    }

    pub(super) fn cover(&self, p: V) -> f32 {
        let d = (p - self.origin) / STEP;
        if d.0 < 0. || d.2 < 0. || d.0.round() as usize >= self.width {
            return 0.;
        }
        self.heights
            .get(self.at(p))
            .map_or(0., |h| (h - p.1).max(0.))
    }

    // Shortest vector out from a nearby rock. Treat each sample as a
    // vertical column so a fish can pass over a summit or round its flank.
    pub(crate) fn offset(&self, p: V, range: f32) -> Option<V> {
        if self.width == 0 || p.1 > self.highest + range {
            return None;
        }
        let span = |x: f32, n: usize| {
            let lo = ((x - range) / STEP).ceil() as usize;
            let hi = ((x + range) / STEP + 1.) as usize;
            lo..hi.min(n)
        };
        let d = p - self.origin;
        let xs = span(d.0, self.width);
        let mut nearest = None;
        let mut limit = range * range;
        for z in span(d.2, self.heights.len() / self.width) {
            let dz = d.2 - z as f32 * STEP;
            if dz * dz >= limit {
                continue;
            }
            for x in xs.clone() {
                let h = self.heights[z * self.width + x];
                if h < p.1 - range {
                    continue;
                }
                let gap = V(d.0 - x as f32 * STEP, (p.1 - h).max(0.), dz);
                let squared = gap.dot(gap);
                if squared < limit {
                    nearest = Some(gap);
                    limit = squared;
                }
            }
        }
        nearest
    }

    fn shelter(&self, p: V) -> f32 {
        let k = self.at(p);
        let (x, z) = ((k % self.width) as i32, (k / self.width) as i32);
        let mut blocked = 0.;
        for (dx, dz) in [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ] {
            let mut slope = 0_f32;
            for step in [2, 4, 7, 11] {
                let (i, j) = (x + dx * step, z + dz * step);
                if !(0..self.width as i32).contains(&i)
                    || !(0..(self.heights.len() / self.width) as i32).contains(&j)
                {
                    break;
                }
                let rise = self.heights[j as usize * self.width + i as usize] - p.1;
                let run = STEP
                    * step as f32
                    * if dx == 0 || dz == 0 {
                        1.
                    } else {
                        std::f32::consts::SQRT_2
                    };
                slope = slope.max((rise - 0.025) / run);
            }
            blocked += slope / (1. + slope * slope).sqrt();
        }
        blocked / 8.
    }
}

pub(super) fn weather(mesh: &mut Mesh, start: usize, first_index: usize) -> Relief {
    let relief = Relief::new(mesh, start, first_index);
    for v in &mut mesh.vertices[start..] {
        // Material 1 has no UV atlas. Both fields are continuous across
        // the longitude seam and shared by all views of this stone.
        v.uv = [relief.shelter(v.p), v.p.1 - sand_height(v.p.0, v.p.2)];
    }
    relief
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    #[test]
    fn nearby_faces_shelter_a_hollow_but_not_their_summits() {
        let mut mesh = Mesh::default();
        let face = |mesh: &mut Mesh, y, z| {
            let skin = Skin::new(1, V::UP);
            mesh.patch(1, 1, |u, v| {
                skin.v(V(1.6 * u - 0.8, y, z + 0.6 * v), V::UP, u, v, 0.)
            });
        };
        face(&mut mesh, 0., -0.3);
        let p = V(0., 0., 0.);
        assert_eq!(Relief::new(&mesh, 0, 0).shelter(p), 0.);
        face(&mut mesh, 0.6, 0.2);
        let one = Relief::new(&mesh, 0, 0).shelter(p);
        assert!(one > 0.25);
        face(&mut mesh, 0.6, -0.8);
        let relief = Relief::new(&mesh, 0, 0);
        assert!(relief.shelter(p) > one + 0.25);
        assert_eq!(relief.shelter(V(0., 0.6, 0.4)), 0.);
    }

    #[test]
    fn boulders_measure_clearance_from_the_local_sand_surface() {
        let mut mesh = Mesh::default();
        super::super::rocks(&mut mesh);
        let mut exposed = false;
        let mut sheltered = false;
        for v in mesh.vertices {
            let [cover, height] = v.uv;
            assert!((0.0..=1.0).contains(&cover));
            assert_eq!(height, v.p.1 - sand_height(v.p.0, v.p.2));
            exposed |= height > 0.5 && cover < 0.05;
            sheltered |= (0.0..0.2).contains(&height) && cover > 0.5;
        }
        assert!(exposed && sheltered);
    }
}
