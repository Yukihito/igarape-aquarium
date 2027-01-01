//! Static waterline for surface contacts, alarm paths and wave reflection. One centimetre per cell, centred
//! at the origin, in the same XZ coordinates as the wave shaders.
#[cfg(any(windows, test))]
mod meniscus;

use super::{Mesh, V};
use crate::scene::Material;

pub const WIDTH: usize = 1200;
pub const HEIGHT: usize = 2200;
const WATER: u8 = 1;
const BANK: u8 = 48;
const STONE: u8 = 255;

// Keep the CPU query and Metal texture on the same centimetre grid. The
// default is the bare terrain used by simulations without a scenery mesh.
#[derive(Default)]
pub struct Waterline {
    pixels: Vec<[u8; 2]>,
    // Only exposed solids, binned separately from the submerged footing
    // used by walking legs. A tap can hit their sides as well as their tops.
    solids: std::collections::HashMap<(i32, i32), Vec<[V; 3]>>,
}

fn tile(p: V) -> (i32, i32) {
    ((p.0 * 4.).floor() as i32, (p.2 * 4.).floor() as i32)
}

// Two-sided segment/triangle test. The ray ends at the water, so a
// submerged corner of an otherwise exposed block cannot intercept it.
fn intercepts(eye: V, ray: V, [a, b, c]: [V; 3]) -> bool {
    let (u, v) = (b - a, c - a);
    let h = ray.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-12 {
        return false;
    }
    let delta = eye - a;
    let s = delta.dot(h) / det;
    if !(0. ..=1.).contains(&s) {
        return false;
    }
    let q = delta.cross(u);
    let t = ray.dot(q) / det;
    t >= 0. && s + t <= 1. && (0. ..=1.).contains(&(v.dot(q) / det))
}

impl Waterline {
    pub fn pixels(&self) -> &[[u8; 2]] {
        &self.pixels
    }

    fn insert(&mut self, face: [V; 3]) {
        let [(a, b), (c, d), (e, f)] = face.map(tile);
        for x in a.min(c).min(e)..=a.max(c).max(e) {
            for z in b.min(d).min(f)..=b.max(d).max(f) {
                self.solids.entry((x, z)).or_default().push(face);
            }
        }
    }

    fn clear_sight(&self, eye: V, target: V) -> bool {
        let (a, b) = tile(eye);
        let (c, d) = tile(target);
        let ray = target - eye;
        for x in a.min(c)..=a.max(c) {
            for z in b.min(d)..=b.max(d) {
                if let Some(faces) = self.solids.get(&(x, z))
                    && faces.iter().any(|&face| intercepts(eye, ray, face))
                {
                    return false;
                }
            }
        }
        true
    }

    // Same linear sampling as waterline() in assets/shaders/bank.h. An RG8 distance
    // unit is 2 mm; sampling just the nearest cell snaps the wet edge.
    fn open(&self, p: V) -> bool {
        if self.pixels.is_empty() {
            return super::flooded(p.0, p.2);
        }
        let x = p.0 * 100. + WIDTH as f32 * 0.5 - 0.5;
        let z = p.2 * 100. + HEIGHT as f32 * 0.5 - 0.5;
        if !(0. ..(WIDTH - 1) as f32).contains(&x) || !(0. ..(HEIGHT - 1) as f32).contains(&z) {
            return false;
        }
        let i = z as usize * WIDTH + x as usize;
        let row = |i: usize| {
            let a = self.pixels[i][0] as f32;
            a + (self.pixels[i + 1][0] as f32 - a) * x.fract()
        };
        let a = row(i);
        a + (row(i + WIDTH) - a) * z.fract() > 1.
    }

    /// A point directly on exposed water, independent of camera visibility.
    pub fn contact(&self, point: V) -> Option<Source<'_>> {
        let p = V(point.0, 0., point.2);
        (self.open(p) && super::flooded(p.0, p.2) && self.clear_sight(p + V::UP, p)).then_some(
            Source {
                point: p,
                water: self,
            },
        )
    }

    pub fn tap(&self, eye: V, point: V) -> Option<Source<'_>> {
        let source = self.contact(point)?;
        self.clear_sight(eye, source.point).then_some(source)
    }
}

/// A validated wave origin shared by visible ripples and alarm responses.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    point: V,
    water: &'a Waterline,
}

impl Source<'_> {
    pub fn point(self) -> V {
        self.point
    }

    // Only the direct front triggers an alarm. Sample at most half a
    // texel apart, even for long steps crossing a single dry cell.
    pub(crate) fn reaches(self, target: V) -> bool {
        let delta = target - self.point;
        let n = (delta.0.hypot(delta.2) * 200.).ceil().max(1.) as usize;
        (1..=n).all(|i| self.water.open(self.point + delta * (i as f32 / n as f32)))
    }
}

// Project only solid surfaces. Taking the highest priority at a sample
// keeps submerged triangles from punching holes in exposed concrete.
fn raster(cells: &mut [u8], points: [V; 3], terrain: bool) {
    let [a, b, c] = points.map(|V(x, y, z)| {
        V(
            x * 100. + WIDTH as f32 * 0.5 - 0.5,
            y,
            z * 100. + HEIGHT as f32 * 0.5 - 0.5,
        )
    });
    let x0 = a.0.min(b.0).min(c.0).ceil() as usize;
    let x1 = (a.0.max(b.0).max(c.0).floor() + 1.) as usize;
    let z0 = a.2.min(b.2).min(c.2).ceil() as usize;
    let z1 = (a.2.max(b.2).max(c.2).floor() + 1.) as usize;
    let u = b - a;
    let v = c - a;
    let det = u.0 * v.2 - u.2 * v.0;
    if det.abs() < 1e-6 || x0 >= x1.min(WIDTH) {
        return;
    }
    for j in z0..z1.min(HEIGHT) {
        let z = j as f32 - a.2;
        for i in x0..x1.min(WIDTH) {
            let x = i as f32 - a.0;
            let s = (x * v.2 - z * v.0) / det;
            let t = (z * u.0 - x * u.2) / det;
            if s.min(t) < -1e-5 || s + t > 1.00001 {
                continue;
            }
            let above = a.1 + s * u.1 + t * v.1 >= 0.;
            let cell = &mut cells[j * WIDTH + i];
            if terrain {
                *cell = (*cell).max(if above { BANK } else { WATER });
            } else if above {
                *cell = STONE;
            }
        }
    }
}

// Propagate the nearest dry cell, not the accumulated length of grid
// steps. This keeps circular wavefronts round at the ends of the kerb.
fn sweep(nearest: &mut [usize], i: usize, neighbors: [usize; 4]) {
    if nearest[i] == i {
        return;
    }
    let mut best = nearest[i];
    let square = |j: usize| {
        if j == usize::MAX {
            return 52 * 52;
        }
        let x = (i % WIDTH).abs_diff(j % WIDTH);
        let z = (i / WIDTH).abs_diff(j / WIDTH);
        x * x + z * z
    };
    let mut d = square(best);
    for j in neighbors {
        let candidate = nearest[j];
        let r = square(candidate);
        if r < d {
            best = candidate;
            d = r;
        }
    }
    nearest[i] = best;
}

// RG8: distance to the waterline in 2 mm units, then reflectivity.
// The outermost row and column lie entirely on dry land.
pub fn build(mesh: &Mesh, scenery_end: usize) -> Waterline {
    let mut water = Waterline::default();
    let mut cells = vec![0; WIDTH * HEIGHT];
    for face in mesh.indices[..scenery_end].chunks_exact(3) {
        let kind = Material::decode(mesh.vertices[face[0] as usize].material)
            .expect("validated shore mesh");
        let terrain = matches!(kind, Material::Pavement | Material::Soil);
        if terrain || matches!(kind, Material::Stone | Material::Curb | Material::Grit) {
            let points = [0, 1, 2].map(|k| mesh.vertices[face[k] as usize].p);
            if terrain || points.iter().any(|p| p.1 >= 0.) {
                if !terrain {
                    water.insert(points);
                }
                raster(&mut cells, points, terrain);
            }
        }
    }
    let mut nearest: Vec<_> = cells
        .iter()
        .enumerate()
        .map(|(i, &c)| if c == WATER { usize::MAX } else { i })
        .collect();
    let interior = WIDTH + 1..cells.len() - WIDTH - 1;
    for i in interior.clone() {
        sweep(
            &mut nearest,
            i,
            [i - 1, i - WIDTH - 1, i - WIDTH, i - WIDTH + 1],
        );
    }
    for i in interior.rev() {
        sweep(
            &mut nearest,
            i,
            [i + 1, i + WIDTH + 1, i + WIDTH, i + WIDTH - 1],
        );
    }
    water.pixels = nearest
        .into_iter()
        .enumerate()
        .map(|(i, j)| {
            if i == j {
                return [0, 0];
            }
            if j == usize::MAX {
                return [255, 0];
            }
            let x = (i % WIDTH).abs_diff(j % WIDTH) as f32;
            let z = (i / WIDTH).abs_diff(j / WIDTH) as f32;
            let distance = (x * x + z * z).sqrt() - 0.5;
            [(5. * distance).round() as u8, cells[j]]
        })
        .collect();
    water
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_kerbs_reflect_and_the_washout_stays_open() {
        let mut m = Mesh::default();
        super::super::verge::shoulder(&mut m, 1.);
        super::super::verge::shoulder(&mut m, -1.);
        super::super::pavement(&mut m);
        let line = build(&m, m.indices.len());
        let sample = |x: i32, z: i32| {
            let i = (x + (WIDTH / 2) as i32) as usize;
            let j = (z + (HEIGHT / 2) as i32) as usize;
            line.pixels()[j * WIDTH + i]
        };
        // Distances are measured to the face, not to the centre of a block.
        assert_eq!(sample(420, -270), [98, STONE]);
        assert_eq!(sample(-421, 400), [98, STONE]);
        assert_eq!(sample(447, -270), [0, 0]);
        // The former kerb line is open here, with only a soft soil bank.
        assert_eq!(sample(445, -500)[1], BANK);
        for x in 410..460 {
            assert!(sample(x, -500)[0] > 0);
        }
        let start = V(4.105, 0., -4.995);
        assert!(line.contact(start).unwrap().reaches(V(4.595, 0., -4.995)));
        // A single fallen block has both an exposed top and a submerged tip.
        assert_eq!(sample(445, -594), [0, 0]);
        assert_eq!(sample(425, -594)[1], STONE);
        assert!(sample(434, -577)[0] > 0);
        let a = V(4.255, 0., -5.935);
        let b = V(4.605, 0., -5.935);
        assert!(line.contact(b).is_some());
        assert!(!line.contact(a).unwrap().reaches(b));
    }

    #[test]
    fn subcell_edges_use_filtered_clearance_and_real_geometry() {
        let mut line = Waterline {
            pixels: vec![[3, BANK]; WIDTH * HEIGHT],
            ..Default::default()
        };
        let p = V(-3.005, 0., 0.005);
        let i = HEIGHT / 2 * WIDTH + WIDTH / 2 - 301;
        line.pixels[i] = [0, 0];
        assert!(!line.open(p));
        assert!(!line.open(p + V(0.002, 0., 0.)));
        assert!(line.open(p + V(0.004, 0., 0.)));
        // This chip misses every grid centre. It can still intercept a
        // click, including a ray through its side from either direction.
        let q = p + V(0.005, 0., 0.);
        assert!(line.contact(q).is_some());
        line.insert([
            q + V(-0.001, 0.01, -0.001),
            q + V(0.001, 0.01, -0.001),
            q + V(0., 0.01, 0.001),
        ]);
        assert!(line.contact(q).is_none());
        let side = [
            q + V(0., -0.01, -0.01),
            q + V(0., 0.03, -0.01),
            q + V(0., 0.01, 0.01),
        ];
        assert!(intercepts(q + V(-0.1, 0.02, 0.), V(0.2, -0.02, 0.), side));
        assert!(intercepts(q + V(0.1, 0.02, 0.), V(-0.2, -0.02, 0.), side));
        assert!(!line.open(V(f32::NAN, 0., 0.)));
        assert!(!line.open(V(-6.01, 0., 0.)));
    }

    #[test]
    fn the_same_barrier_stops_swimmer_and_crawler_alarms() {
        use crate::life::{Alarms, Poses, SWIMMERS};
        // Put a narrow dry rim around the impact, then remove it without
        // changing the animal's position, the clock or the impact strength.
        for (id, t) in [(0, 17.65), (SWIMMERS, 1.5)] {
            let mut poses = Poses::default();
            let quiet = Alarms::default();
            quiet.sample(&mut poses, t);
            let V(x, _, z) = poses.body(id).center;
            let V(a, _, b) = poses.body(id).forward;
            let at = V(x, 0., z) + V(-b, 0., a).unit() * 0.16;
            let mut water = Waterline {
                pixels: vec![[255, 0]; WIDTH * HEIGHT],
                ..Default::default()
            };
            let i = (at.0 * 100. + WIDTH as f32 * 0.5) as usize;
            let j = (at.2 * 100. + HEIGHT as f32 * 0.5) as usize;
            let impact = |water: &Waterline| {
                let mut alarms = Alarms::default();
                alarms.tap(water.contact(at).unwrap(), t);
                let mut poses = Poses::default();
                alarms.sample(&mut poses, t + 0.91);
                poses.body(id)
            };
            quiet.sample(&mut poses, t + 0.91);
            let baseline = poses.body(id);
            assert!(impact(&water) != baseline);
            for row in j - 6..=j + 6 {
                for col in i - 6..=i + 6 {
                    if row.abs_diff(j).max(col.abs_diff(i)) >= 3 {
                        water.pixels[row * WIDTH + col] = [0, 0];
                    }
                }
            }
            assert!(impact(&water) == baseline);
        }
    }

    #[test]
    fn a_single_dry_cell_can_stop_a_long_direct_front() {
        let mut line = Waterline {
            pixels: vec![[255, 0]; WIDTH * HEIGHT],
            ..Default::default()
        };
        let i = HEIGHT / 2 * WIDTH + WIDTH / 2 - 301;
        line.pixels[i - 1] = [3, STONE];
        line.pixels[i] = [0, 0];
        line.pixels[i + 1] = [3, STONE];
        let at = V(-3.431, 0., 0.005);
        let to = V(-2.57, 0., 0.005);
        assert!(!line.contact(at).unwrap().reaches(to));
        line.pixels[i] = [3, STONE];
        assert!(line.contact(at).unwrap().reaches(to));
    }

    #[test]
    fn only_the_exposed_part_of_a_sloping_face_blocks_water() {
        let mut cells = vec![WATER; WIDTH * HEIGHT];
        let face = [V(0., -0.05, 0.), V(0.2, 0.05, 0.), V(0., -0.05, 0.2)];
        raster(&mut cells, face, false);
        let row = HEIGHT / 2 * WIDTH + WIDTH / 2;
        assert_eq!(cells[row + 9], WATER);
        assert_eq!(cells[row + 10], STONE);
        raster(&mut cells, face.map(|p| p - V::UP), true);
        assert_eq!(cells[row + 10], STONE);
    }
}
