//! Treat each spray as one porous volume, even on crossed cards. Project
//! volumes into a grid perpendicular to each ray so even separate trees
//! can shade each other without tracing against every tree on the horizon.
use super::{Mesh, Rng, Spray, V, leaves, route};
use std::{collections::HashMap, ops::Range};

struct Clump {
    center: V,
    radius: f32,
    depth: f32,
    vertices: Range<usize>,
}

#[derive(Default)]
pub(super) struct Canopy(Vec<Clump>);

impl Canopy {
    // The roadside uses a much finer grid than the horizon. One volume
    // per shoot accounts for the leaves within the cutout, not the quad.
    pub(super) fn branch(&mut self, s: &Spray, vertices: Range<usize>) {
        if s.width > 0. {
            self.0.push(Clump {
                center: route::Section::at(s.base.2).point(s.base + s.stem * 0.56),
                radius: 0.46 * s.width,
                depth: 0.77,
                vertices,
            });
        }
    }

    pub(super) fn fan(&mut self, center: V, width: f32, length: f32, vertices: Range<usize>) {
        self.0.push(Clump {
            center,
            radius: 0.48 * (width * length).sqrt(),
            depth: 0.68,
            vertices,
        });
    }

    pub(super) fn bake_verge(&self, m: &mut Mesh, wood: Range<usize>) {
        // Sample the hemisphere separately from the sun. A shrub can be
        // shaded from the west and still see a wide patch of open sky.
        let rays = [
            crate::street::sun(),
            V::UP,
            V(1., 0.75, 0.).unit(),
            V(-1., 0.75, 0.).unit(),
            V(0., 0.75, 1.).unit(),
            V(0., 0.75, -1.).unit(),
        ];
        let grids = rays.map(|d| Projection::new(&self.0, d, 0.5));
        let exposure = |p| {
            let sun = grids[0].transmission(p);
            let sky = grids[1..].iter().map(|g| g.transmission(p)).sum::<f32>() * 0.2;
            crate::scene::branch_light(sun, sky)
        };
        for tuft in &self.0 {
            for v in &mut m.vertices[tuft.vertices.clone()] {
                v.animal = exposure(v.p.lerp(tuft.center, 0.16));
            }
        }
        for v in &mut m.vertices[wood] {
            v.animal = exposure(v.p);
        }
    }

    pub(super) fn add(&mut self, m: &mut Mesh, rng: &mut Rng, spray: Spray) {
        let center = spray.base + spray.stem * 0.54;
        let radius = spray.width * 0.49;
        // Several separate fans make up each branch. The larger cutouts
        // already depict a whole bush or crown, with many layers of leaves.
        let depth = match spray.tile {
            super::TWIG => 0.30,
            super::BOUGH => 0.48,
            super::SHRUB => 1.28,
            super::CROWN => 1.65,
            _ => unreachable!(),
        };
        let start = m.vertices.len();
        leaves(m, rng, spray);
        self.0.push(Clump {
            center,
            radius,
            depth,
            vertices: start..m.vertices.len(),
        });
    }

    pub(super) fn bake(&self, m: &mut Mesh) {
        let sun = crate::street::sun();
        let sky = [V(0., 1., 1.), V(0.866, 1., -0.5), V(-0.866, 1., -0.5)];
        for (i, dir) in [sun, sky[0].unit(), sky[1].unit(), sky[2].unit()]
            .into_iter()
            .enumerate()
        {
            let grid = Projection::new(&self.0, dir, 2.);
            for tuft in &self.0 {
                for v in &mut m.vertices[tuft.vertices.clone()] {
                    // Card corners are mostly transparent. Sample inward,
                    // near the actual outer leaves, then interpolate on GPU.
                    let light = grid.transmission(v.p.lerp(tuft.center, 0.27));
                    if i == 0 {
                        v.motion = 0.;
                        v.jaw_gill = [light, 0.];
                    } else {
                        v.jaw_gill[1] += light / 3.;
                    }
                }
            }
        }
    }
}

struct Projection<'a> {
    direction: V,
    right: V,
    up: V,
    pitch: f32,
    cells: HashMap<(i32, i32), Vec<&'a Clump>>,
}

impl<'a> Projection<'a> {
    fn new(clumps: &'a [Clump], direction: V, pitch: f32) -> Self {
        let right = if direction == V::UP {
            V(1., 0., 0.)
        } else {
            direction.cross(V::UP).unit()
        };
        let up = right.cross(direction);
        let mut cells = HashMap::<_, Vec<_>>::new();
        for tuft in clumps {
            let bounds = |axis: V| {
                let p = tuft.center.dot(axis);
                cell(p - tuft.radius, pitch)..=cell(p + tuft.radius, pitch)
            };
            for x in bounds(right) {
                for y in bounds(up) {
                    cells.entry((x, y)).or_default().push(tuft);
                }
            }
        }
        Self {
            direction,
            right,
            up,
            pitch,
            cells,
        }
    }

    fn transmission(&self, p: V) -> f32 {
        let key = (
            cell(p.dot(self.right), self.pitch),
            cell(p.dot(self.up), self.pitch),
        );
        let Some(clumps) = self.cells.get(&key) else {
            return 1.;
        };
        let mut depth = 0.;
        for tuft in clumps {
            let d = tuft.center - p;
            let along = d.dot(self.direction);
            if along <= -tuft.radius {
                continue;
            }
            let offset = d - self.direction * along;
            let chord2 = tuft.radius * tuft.radius - offset.dot(offset);
            if chord2 <= 0. {
                continue;
            }
            // A full central chord has the specified optical depth. Clip
            // at the receiver, tapering density towards the clump's rim.
            let half = chord2.sqrt();
            let length = (along + half).clamp(0., 2. * half);
            depth += tuft.depth * 0.5 * length * half / (tuft.radius * tuft.radius);
        }
        (-depth).exp()
    }
}

fn cell(x: f32, pitch: f32) -> i32 {
    (x / pitch).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clump(center: V) -> Clump {
        Clump {
            center,
            radius: 1.,
            depth: 1.,
            vertices: 0..0,
        }
    }

    #[test]
    fn only_the_path_toward_the_light_absorbs_it() {
        let sun = crate::street::sun();
        let center = V(-2., 3., 4.);
        let clumps = [clump(center)];
        let light = Projection::new(&clumps, sun, 2.);
        assert_eq!(light.transmission(center + sun * 2.), 1.);
        assert!((light.transmission(center) - (-0.5_f32).exp()).abs() < 1e-5);
        assert!((light.transmission(center - sun * 2.) - (-1.0_f32).exp()).abs() < 1e-5);
        let edge = center - sun * 2. + light.right * 0.8;
        assert!(light.transmission(edge) > light.transmission(center));
        assert_eq!(light.transmission(edge + light.right), 1.);
    }

    #[test]
    fn overlapping_branches_multiply_transmission_without_closing_the_sky() {
        let sun = crate::street::sun();
        let clumps = [clump(sun * 3.), clump(sun * 6.)];
        let hit = Projection::new(&clumps, sun, 0.5).transmission(V::default());
        assert!((hit - (-2.0_f32).exp()).abs() < 1e-5);
        let skylight = Projection::new(&clumps, V(0., 1., 1.).unit(), 0.5);
        assert_eq!(skylight.transmission(V::default()), 1.);
    }
}
