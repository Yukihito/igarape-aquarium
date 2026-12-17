//! Plan a retreat across sand with clearance for the whole animal. The two
//! clearance maps distinguish space to walk below a leaf from space to swim.
mod cover;
use crate::{
    habitat::{Floor, bed, shrimp_roots},
    math::V,
    mesh::Mesh,
};
use std::collections::VecDeque;

const STEP: f32 = 0.12;
const WIDTH: usize = 76;
const HEIGHT: usize = 74;
const CELLS: usize = WIDTH * HEIGHT;
const ORIGIN: V = V(-4.25, 0., -4.7);

fn cell(p: V) -> Option<usize> {
    let x = ((p.0 - ORIGIN.0) / STEP).round() as isize;
    let z = ((p.2 - ORIGIN.2) / STEP).round() as isize;
    ((0..WIDTH as isize).contains(&x) && (0..HEIGHT as isize).contains(&z))
        .then(|| z as usize * WIDTH + x as usize)
}
fn center(i: usize) -> V {
    ORIGIN + V((i % WIDTH) as f32 * STEP, 0., (i / WIDTH) as f32 * STEP)
}
pub(super) fn radius(scale: f32) -> f32 {
    0.65 * scale + 0.035
}

#[derive(Clone, Copy)]
pub(super) struct Keepout {
    pub a: V,
    pub b: V,
    pub radius: f32,
}
impl Keepout {
    pub fn nearest(&self, p: V) -> V {
        let span = self.b - self.a;
        let t = ((p - self.a).dot(span) / span.dot(span).max(1e-6)).clamp(0., 1.);
        self.a + span * t
    }
    fn distance(&self, p: V) -> f32 {
        (p - self.nearest(p)).len() - self.radius
    }
    pub fn blocks(&self, start: V, end: V, room: f32) -> bool {
        let limit = self.distance(start).min(room);
        !along(start, end, |p| self.distance(p) >= limit - 1e-6)
    }
}

fn along(a: V, b: V, mut clear: impl FnMut(V) -> bool) -> bool {
    let steps = ((b - a).len() / (STEP * 0.48)).ceil().max(1.) as usize;
    (0..=steps).all(|i| clear(a.lerp(b, i as f32 / steps as f32)))
}

pub(super) struct RefugeMap {
    pub floor: Floor,
    cover: cover::Cover,
    ground: Vec<f32>,
    solid: Vec<f32>,
    water: Vec<f32>,
    foliage: Vec<f32>,
}
impl RefugeMap {
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let mut cover = cover::Cover::new();
        let mut low = vec![false; CELLS];
        let mut high = low.clone();
        let mut solid = low.clone();
        let mut foliage = low.clone();
        // Conservative footprints of the actual rendered triangles. Ignore sand
        // and gravel; include the lateral displacement of swaying leaf tips.
        for (index, triangle) in mesh.indices.chunks_exact(3).enumerate() {
            if mesh.floor_detail.contains(&(index * 3)) {
                continue;
            }
            let v = [triangle[0], triangle[1], triangle[2]].map(|i| &mesh.vertices[i as usize]);
            if !matches!(v[0].material as u8, 1 | 2 | 3 | 4 | 11 | 12) {
                continue;
            }
            let leafy = matches!(v[0].material as u8, 3 | 4 | 12);
            let mut x0 = f32::MAX;
            let mut x1 = f32::MIN;
            let mut z0 = f32::MAX;
            let mut z1 = f32::MIN;
            let mut bottom = f32::MAX;
            for v in v {
                let V(x, y, z) = v.p;
                let sway = 0.086 * v.motion;
                x0 = x0.min(x - sway);
                x1 = x1.max(x + sway);
                z0 = z0.min(z - sway);
                z1 = z1.max(z + sway);
                // A bending blade also moves vertically by up to
                // .62 * .079 of its own travel, excluding the stem.
                let lift = if leafy {
                    0.05 * (v.motion - v.jaw_gill[1])
                } else {
                    0.
                };
                bottom = bottom.min(y - lift - bed(x, z));
            }
            if bottom > 1.33 {
                continue;
            }
            let face = (leafy || v[0].material as u8 == 2).then(|| cover.face(v.map(|v| v.p)));
            let bound = |x: f32, o: f32| ((x - o) / STEP).round() as i32;
            for z in bound(z0, ORIGIN.2).max(0)..=bound(z1, ORIGIN.2).min(HEIGHT as i32 - 1) {
                for x in bound(x0, ORIGIN.0).max(0)..=bound(x1, ORIGIN.0).min(WIDTH as i32 - 1) {
                    let i = z as usize * WIDTH + x as usize;
                    if let Some(f) = face {
                        cover.register(i, f);
                    }
                    high[i] = true;
                    foliage[i] |= leafy && (0.26..1.05).contains(&bottom);
                    low[i] |= bottom < 0.31;
                    solid[i] |= bottom < 0.31 && matches!(v[0].material as u8, 1 | 2);
                }
            }
        }
        // Only distances within a body length affect navigation.
        let distances = |mask: &[bool]| {
            let mut field = vec![1.2f32; CELLS];
            for (i, _) in mask.iter().enumerate().filter(|(_, occupied)| **occupied) {
                let x = (i % WIDTH) as i32;
                let z = (i / WIDTH) as i32;
                for dz in (-9).max(-z)..=9.min(HEIGHT as i32 - 1 - z) {
                    for dx in (-9).max(-x)..=9.min(WIDTH as i32 - 1 - x) {
                        let k = (z + dz) as usize * WIDTH + (x + dx) as usize;
                        field[k] =
                            field[k].min(((dx * dx + dz * dz) as f32).sqrt() * STEP - 0.71 * STEP);
                    }
                }
            }
            field
        };
        Self {
            cover,
            floor: Floor::new(mesh),
            ground: distances(&low),
            solid: distances(&solid),
            water: distances(&high),
            foliage: distances(&foliage),
        }
    }
    pub(super) fn clearance(&self, p: V, swim: bool) -> f32 {
        Self::distance(p, if swim { &self.water } else { &self.ground })
    }
    pub(super) fn solid_clearance(&self, p: V) -> f32 {
        Self::distance(p, &self.solid)
    }
    // Probe at swimming height. A leaf high above the animal also casts
    // a footprint on the navigation map, but isn't within reach of a leg.
    pub(super) fn beside_surface(&self, body: V, outward: V, scale: f32) -> bool {
        [-0.52, -0.12, 0.18].into_iter().any(|down| {
            let ray = (outward * 0.52 + V::UP * down) * scale;
            self.cover.screened(body, ray)
        })
    }
    fn distance(p: V, field: &[f32]) -> f32 {
        let Some(i) = cell(p) else {
            return -1.;
        };
        let c = center(i);
        let dx = if p.0 >= c.0 { 1 } else { -1 };
        let dz = if p.2 >= c.2 { 1 } else { -1 };
        let x = (i % WIDTH) as i32;
        let z = (i / WIDTH) as i32;
        // Neighboring cell bounds overlap, so clearance varies continuously
        // across their shared edge even at substep walking speeds.
        let mut d = field[i] - (p - c).len();
        for (x, z) in [(x + dx, z), (x, z + dz), (x + dx, z + dz)] {
            if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&z) {
                let k = z as usize * WIDTH + x as usize;
                d = d.max(field[k] - (p - center(k)).len());
            }
        }
        d
    }
    pub fn walk_step(&self, start: V, next: V, room: f32) -> bool {
        let d = self.clearance(next, false);
        d >= room || d >= self.clearance(start, false) - 0.0001
    }
    pub fn can_swim(&self, a: V, b: V, room: f32) -> bool {
        along(a, b, |p| self.clearance(p, true) >= room)
    }
    // A shrimp can pick up food closer to a root than a carrier would
    // normally walk. Check the way out, not just the two grid centres.
    fn walkable(&self, start: V, end: V, room: f32) -> bool {
        if self.clearance(start, false) >= room {
            return along(start, end, |p| self.clearance(p, false) >= room);
        }
        // Near roots a grid edge can hide a dip in clearance. Sample at
        // roughly the distance travelled during one walking substep.
        let steps = ((end - start).len() / 0.01).ceil().max(1.) as usize;
        let mut previous = start;
        (1..=steps).all(|i| {
            let p = start.lerp(end, i as f32 / steps as f32);
            let clear = self.walk_step(previous, p, room);
            previous = p;
            clear
        })
    }
    pub(super) fn shelter(&self, p: V, heading: V, room: f32, rival: V) -> (f32, f32) {
        let body = V(p.0, self.floor.height(p) + 0.32 * room, p.2);
        self.cover.fractions(body, heading, room, rival)
    }

    // Returned in reverse order: the last waypoint is the next one to visit.
    pub fn retreat(&self, start: V, rival: V, room: f32, others: &[Keepout]) -> Option<Vec<V>> {
        let begin = cell(start)?;
        let space = |p: V| {
            others
                .iter()
                .fold(self.clearance(p, false), |d, o| d.min(o.distance(p)))
        };
        let mut parent = vec![usize::MAX; CELLS];
        let mut steps = vec![0u16; CELLS];
        let mut queue = VecDeque::from([begin]);
        parent[begin] = begin;
        let mut best = None;
        let mut best_cost = f32::INFINITY;
        while let Some(i) = queue.pop_front() {
            let p = center(i);
            let available = space(p);
            let cost = steps[i] as f32 * STEP;
            if cost > best_cost + 1.5 {
                break;
            }
            let edge = shrimp_roots()
                .map(|r| (p - r).len())
                .fold(f32::INFINITY, f32::min);
            // Settle beside the crown, with braking/turning room and space for
            // the carried grain. The same crown can offer several distinct sides.
            if (p - start).len() > 0.60
                && self.foliage[i] < room + 0.27
                && available >= room + 0.085
            {
                let heading = (p - start).unit();
                let toward = heading.dot((V(rival.0, 0., rival.2) - start).unit());
                let base = cost + toward + 0.4 * edge + 4.8 * self.foliage[i].max(0.);
                if base < best_cost {
                    let (roof, hidden) = self.shelter(p, heading, room, rival);
                    let score = base + 2.0 * (1. - roof) + 1.4 * (1. - hidden);
                    // An unreachable pocket must not displace a usable one.
                    if score < best_cost
                        && let Some(path) = self.route(start, begin, i, &parent, room, others)
                    {
                        best_cost = score;
                        best = Some(path);
                    }
                }
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let x = (i % WIDTH) as i32 + dx;
                let z = (i / WIDTH) as i32 + dz;
                if !(0..WIDTH as i32).contains(&x) || !(0..HEIGHT as i32).contains(&z) {
                    continue;
                }
                let n = z as usize * WIDTH + x as usize;
                if parent[n] != usize::MAX {
                    continue;
                }
                let q = center(n);
                let limit = room + 0.06;
                let can_leave = |before: f32, now: f32, after: f32| {
                    after >= limit || (before < limit && after >= before - 0.045 && now < limit)
                };
                if !can_leave(self.clearance(start, false), self.ground[i], self.ground[n])
                    || others
                        .iter()
                        .any(|o| !can_leave(o.distance(start), o.distance(p), o.distance(q)))
                {
                    continue;
                }
                parent[n] = i;
                steps[n] = steps[i] + 1;
                queue.push_back(n);
            }
        }
        best
    }

    fn route(
        &self,
        start: V,
        begin: usize,
        mut i: usize,
        parent: &[usize],
        room: f32,
        others: &[Keepout],
    ) -> Option<Vec<V>> {
        let mut route = vec![center(i)];
        while parent[i] != begin {
            i = parent[i];
            route.push(center(i));
        }
        let mut path = Vec::new();
        let mut at = start;
        while !route.is_empty() {
            // The search grid is optimistic near obstacles. Even the nearest
            // waypoint must be reachable before the shrimp lifts its meal.
            let k = route.iter().position(|&q| {
                self.walkable(at, q, room + 0.025)
                    && !others.iter().any(|o| o.blocks(at, q, room + 0.025))
            })?;
            at = route[k];
            path.push(at);
            route.truncate(k);
        }
        path.reverse();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Skin;

    #[test]
    fn shelter_depends_on_the_side_of_approach_and_gaps_between_leaves() {
        let mut mesh = Mesh::default();
        let y = bed(0., 0.);
        // A horizontal leaf above the body and a hanging leaf on one side.
        mesh.patch(2, 2, |u, v| {
            let p = V(u - 0.5, y + 0.60, v * 0.4 - 0.20);
            Skin::new(4, V::UP).v(p, V::UP, u, v, 0.)
        });
        mesh.patch(2, 2, |u, v| {
            let p = V(u - 0.5, y + 0.32 + v * 0.60, 0.38);
            Skin::new(4, V::UP).v(p, V::UP, u, v, 0.)
        });
        let map = RefugeMap::from_mesh(&mesh);
        let cover = |z: f32, approach: f32| {
            map.cover.fractions(
                V(0., y + 0.16, z),
                V(1., 0., 0.),
                0.45,
                V(0., y + 0.76, approach),
            )
        };
        assert_eq!(cover(0., 0.9), (1., 1.));
        assert_eq!(cover(0., -0.9), (1., 0.));
        // In the same coarse cells as the leaves, but underneath open water.
        assert_eq!(cover(0.29, -0.9), (0., 0.));
    }

    #[test]
    fn a_grid_step_can_hide_an_impassable_dip_beside_a_root() {
        let mut map = RefugeMap::from_mesh(&Mesh::default());
        let i = cell(V::default()).unwrap();
        // A carrier already inside the clearance margin can only move out.
        // Both grid centres are equally clear, but the path dips between them.
        map.ground.fill(0.15);
        let a = center(i);
        let b = center(i + 1);
        assert!(map.walk_step(a, b, 0.36));
        assert!(!map.walkable(a, b, 0.36));
        assert!(map.walkable(a.lerp(b, 0.6), b, 0.36));
    }

    #[test]
    fn detours_around_low_wood_and_walks_under_a_raised_leaf() {
        let mut mesh = Mesh::default();
        // Only the eastern side of the wood has a leaf to shelter beneath.
        for (x0, x1, span, height, material) in
            [(-0.15, 0.15, 0.70, 0.16, 2), (1.05, 1.74, 0.36, 0.56, 4)]
        {
            mesh.patch(3, 3, |u, v| {
                let x = x0 + (x1 - x0) * u;
                let z = (v * 2. - 1.) * span;
                Skin::new(material, V::UP).v(V(x, bed(x, z) + height, z), V::UP, u, v, 0.)
            });
        }
        let map = RefugeMap::from_mesh(&mesh);
        let start = V(-1.44, 0., 0.);
        let room = radius(0.55);
        let path = map
            .retreat(start, start - V(0.42, 0., 0.), room, &[])
            .unwrap();
        assert!(path.len() >= 2);
        assert!(path[0].0 > 0.65);
        assert!(!map.can_swim(start, path[0], room));
        let mut at = start;
        for &q in path.iter().rev() {
            assert!(along(at, q, |p| map.clearance(p, false) >= room));
            at = q;
        }
        let under_leaf = V(1.37, 0., 0.);
        assert!(map.clearance(under_leaf, false) > room);
        assert!(!map.can_swim(under_leaf, under_leaf, room));
    }
}
