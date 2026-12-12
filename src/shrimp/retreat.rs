//! Meal ownership outlives individual routes. A reservation is a snapshot of
//! the current state, so cancelling a route cannot leave a stale destination.
use super::refuge::{Keepout, RefugeMap};
use crate::{food::Food, math::V};

enum Dining {
    Open {
        reconsider_after: f32,
    },
    // Reverse order, as returned by RefugeMap. The final site stays at
    // index zero until the whole route is dropped on arrival or cancellation.
    Carrying {
        path: Vec<V>,
        progress_from: V,
        stalled: f32,
    },
    Covered(V),
}

pub(super) struct Supper {
    pub id: usize,
    pub point: V,
    pub start_radius: f32,
    pub eaten: f32,
    pub duration: f32,
    state: Dining,
    // Failed next waypoints for this meal, local to the current spot.
    blocked: Vec<V>,
}

fn incoming(food: V, position: V, velocity: V) -> bool {
    let gap = food - position;
    let t = (gap.dot(velocity) / velocity.dot(velocity).max(0.0001)).clamp(0., 1.35);
    gap.len() < 0.42 || (t > 0.12 && (gap - velocity * t).len() < 0.72 && gap.len() < 1.55)
}

impl Supper {
    pub fn new(id: usize, point: V, radius: f32) -> Self {
        Self {
            id,
            point,
            start_radius: radius,
            eaten: 0.,
            duration: 7.0 + radius * 100.,
            blocked: Vec::new(),
            state: Dining::Open {
                reconsider_after: 0.9,
            },
        }
    }

    pub fn site(&self) -> Option<V> {
        match &self.state {
            Dining::Open { .. } => None,
            Dining::Carrying { path, .. } => Some(path[0]),
            Dining::Covered(site) => Some(*site),
        }
    }

    pub fn target(&self) -> Option<V> {
        match &self.state {
            Dining::Carrying { path, .. } => path.last().copied(),
            _ => None,
        }
    }

    pub fn find_cover(
        &mut self,
        position: V,
        mut neighbours: impl Iterator<Item = (V, V)>,
        passage: &Passage,
    ) {
        if let Dining::Open { reconsider_after } = self.state
            && self.eaten > reconsider_after
            && let Some((rival, _)) = neighbours.find(|&(p, v)| incoming(self.point, p, v))
            && let Some(path) =
                passage
                    .map
                    .retreat(position, rival, passage.room, &passage.occupied)
            && let Some(&next) = path.last()
            && !self
                .blocked
                .iter()
                .any(|&p| (next - p).len() < passage.room * 0.6)
        {
            self.state = Dining::Carrying {
                path,
                progress_from: position,
                stalled: 0.,
            };
        }
    }

    // Finish this substep in the pose that began it. Eating resumes on the
    // next substep, even when this one ended right at the destination.
    pub fn progress(&mut self, position: V, swimming: bool, dt: f32) {
        let Dining::Carrying {
            path,
            progress_from,
            stalled,
        } = &mut self.state
        else {
            self.eaten += dt;
            return;
        };
        let next = *path.last().unwrap();
        let distance = (next - position).len();
        let reached_bend = !swimming && path.len() > 1 && distance < 0.075;
        if reached_bend {
            path.pop();
        }
        // Turning or shuffling sideways is not progress towards cover.
        if reached_bend || (next - *progress_from).len() - distance > 0.045 {
            self.blocked.clear();
            *progress_from = position;
            *stalled = 0.;
        } else {
            *stalled += dt;
        }
        if !swimming && path.len() == 1 && (path[0] - position).len() < 0.065 {
            self.state = Dining::Covered(path[0]);
        } else if !swimming && *stalled > 3.5 {
            self.blocked.push(next);
            self.state = Dining::Open {
                reconsider_after: self.eaten + 1.,
            };
        }
    }

    fn remaining(&self) -> f32 {
        (1. - self.eaten / self.duration).clamp(0., 1.)
    }

    pub fn radius(&self) -> f32 {
        self.start_radius * self.remaining().powf(0.52)
    }

    pub fn update_grain(meal: &mut Option<Self>, food: &mut Food) {
        if let Some(m) = meal {
            if m.remaining() <= 0. {
                food.finish_meal(m.id);
                *meal = None;
            } else {
                food.handle(m.id, m.point, m.radius(), m.site().is_some());
            }
        }
    }
}

// The first capsule includes the entire swim through touchdown. A carrier
// also reserves its remaining route and the room to settle at the far end.
pub(super) struct Reservation {
    space: Vec<Keepout>,
    guarded: bool,
}

impl Reservation {
    pub fn new(position: V, landing: Option<V>, room: f32, meal: Option<&Supper>) -> Self {
        let mut space = vec![Keepout {
            a: position,
            b: landing.unwrap_or(position),
            radius: room,
        }];
        if let Some(Supper {
            state: Dining::Carrying { path, .. },
            ..
        }) = meal
        {
            let mut last = position;
            for &waypoint in path.iter().rev() {
                space.push(Keepout {
                    a: last,
                    b: waypoint,
                    radius: room + 0.04,
                });
                last = waypoint;
            }
        }
        let site = meal.and_then(Supper::site);
        if let Some(p) = site {
            space.push(Keepout {
                a: p,
                b: p,
                radius: room + 0.12,
            });
        }
        Self {
            space,
            guarded: site.is_some(),
        }
    }
}

pub(super) struct Passage<'a> {
    pub(super) map: &'a RefugeMap,
    room: f32,
    occupied: Vec<Keepout>,
    traffic: Vec<Keepout>,
}

// Keep the full margin for planning a retreat. For passing, a disc of
// 0.52 * scale + 0.028 covers the shell from head to tail in any heading.
const TURNING_FRACTION: f32 = 0.8;

impl<'a> Passage<'a> {
    pub fn new(map: &'a RefugeMap, room: f32, reservations: &[Reservation], index: usize) -> Self {
        let mut occupied = Vec::new();
        let mut traffic = Vec::new();
        for (j, r) in reservations.iter().enumerate() {
            if j != index {
                occupied.extend_from_slice(&r.space);
                if r.guarded {
                    traffic.extend_from_slice(&r.space);
                } else if let Some(&body) = r.space.first() {
                    traffic.push(Keepout {
                        radius: body.radius * TURNING_FRACTION,
                        ..body
                    });
                }
            }
        }
        Self {
            map,
            room,
            occupied,
            traffic,
        }
    }

    pub fn turning_room(&self) -> f32 {
        self.room * TURNING_FRACTION
    }

    pub fn obstacle(&self, start: V, ahead: V) -> Option<&Keepout> {
        self.traffic
            .iter()
            .filter(|o| o.blocks(start, ahead, self.turning_room() + 0.06))
            .min_by(|a, b| {
                (a.nearest(start) - start)
                    .len()
                    .total_cmp(&(b.nearest(start) - start).len())
            })
    }

    pub fn can_swim(&self, start: V, end: V, carrying: bool) -> bool {
        (!carrying || self.map.can_swim(start, end, self.room))
            && !self
                .traffic
                .iter()
                .any(|o| o.blocks(start, end, self.turning_room() + 0.04))
    }

    // A swimming shrimp cannot change its landing once it has taken off.
    // Shorten the approach before launch, leaving room for the walk in.
    pub fn landing(&self, start: V, end: V, carrying: bool, minimum: f32) -> Option<V> {
        if self.can_swim(start, end, carrying) {
            return Some(end);
        }
        if carrying {
            return None;
        }
        let (mut lo, mut hi) = (start, end);
        for _ in 0..8 {
            let mid = lo.lerp(hi, 0.5);
            if self.can_swim(start, mid, false) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ((lo - start).len() > minimum).then_some(lo)
    }

    pub fn can_walk(&self, start: V, end: V, carrying: bool) -> bool {
        (!carrying || self.map.walk_step(start, end, self.room))
            && !self
                .traffic
                .iter()
                .any(|o| o.blocks(start, end, self.turning_room()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        habitat::bed,
        mesh::{Mesh, Skin},
    };

    const ROOM: f32 = 0.36;
    const START: V = V(0., 0., 0.);

    fn shelter() -> RefugeMap {
        let mut mesh = Mesh::default();
        mesh.patch(3, 3, |u, v| {
            let x = 1.05 + 0.69 * u;
            let z = (v * 2. - 1.) * 0.36;
            Skin::new(4, V::UP).v(V(x, bed(x, z) + 0.56, z), V::UP, u, v, 0.)
        });
        RefugeMap::from_mesh(&mesh)
    }

    fn eating() -> (Food, Supper) {
        let mut food = Food::default();
        let p = V(0., bed(0., 0.), 0.);
        assert!(food.drop_wafer(p));
        food.step(0.125);
        let radius = food.grasp(0, p, 0.1).unwrap();
        let mut m = Supper::new(0, p, radius);
        m.progress(START, false, 1.);
        (food, m)
    }

    fn threatened(m: &mut Supper, passage: &Passage) {
        let rival = m.point - V(0.3, 0., 0.);
        m.find_cover(START, std::iter::once((rival, V::default())), passage);
    }

    #[test]
    fn a_swimmer_reserves_its_approach_and_landing_even_before_a_grasp() {
        let map = RefugeMap::from_mesh(&Mesh::default());
        let end = V(1.8, 0., 0.);
        let arrival = Reservation::new(end + V(0., 0., 1.), Some(end), ROOM, None);
        let passage = Passage::new(&map, ROOM, &[arrival], 1);
        let landing = passage.landing(START, end, false, 0.7).unwrap();
        assert!(landing.0 > 0.7 && (end - landing).len() > 2. * passage.turning_room());
        assert!(passage.landing(landing, end, false, 0.7).is_none());
        assert!(!passage.can_walk(landing, end, false));
        assert!(passage.can_walk(landing, START, false));
        assert!(!passage.can_swim(V(0., 0., 0.5), V(3., 0., 0.5), false));
    }

    #[test]
    fn only_a_closing_or_nearby_rival_is_a_threat() {
        assert!(incoming(START, V(1., 0., 0.), V(-0.6, 0., 0.)));
        assert!(!incoming(START, V(1., 0., 0.), V(0.6, 0., 0.)));
        assert!(!incoming(START, V(0., 2., 0.), V(0.5, 0., 0.)));
    }

    #[test]
    fn no_reachable_cover_keeps_the_grain_and_reserves_no_route() {
        let map = RefugeMap::from_mesh(&Mesh::default());
        let (food, mut m) = eating();
        threatened(&mut m, &Passage::new(&map, ROOM, &[], 0));
        assert_eq!(m.site(), None);
        assert_eq!(m.target(), None);
        let r = Reservation::new(START, None, ROOM, Some(&m));
        assert!(!r.guarded);
        assert_eq!(r.space.len(), 1); // Body only.
        assert_eq!(food.count, 1);
    }

    #[test]
    fn a_persistent_rival_cannot_restart_the_same_stalled_trip() {
        let map = shelter();
        let free = Passage::new(&map, ROOM, &[], 0);
        let (mut food, mut m) = eating();
        threatened(&mut m, &free);
        let next = m.target().unwrap();
        // Sideways motion without getting any closer must not reset the timer.
        let side = V(-next.2, 0., next.0).unit() * 0.06;
        for tick in 0..30 {
            m.progress(if tick % 2 == 0 { side } else { START }, false, 0.125);
        }
        assert!(m.site().is_none());
        let mut meal = Some(m);
        for _ in 0..120 {
            let Some(m) = meal.as_mut() else { break };
            threatened(m, &free);
            assert!(m.target().is_none());
            m.progress(START, false, 0.125);
            Supper::update_grain(&mut meal, &mut food);
        }
        assert!(meal.is_none());
        assert_eq!(food.eaten[3], 1);
    }

    #[test]
    fn stalled_carrier_releases_the_path_then_replans_with_the_same_grain() {
        let map = shelter();
        let (mut food, mut m) = eating();
        let free = Passage::new(&map, ROOM, &[], 0);
        threatened(&mut m, &free);
        let old = m.site().unwrap();
        let id = m.id;
        let mut meal = Some(m);
        Supper::update_grain(&mut meal, &mut food);
        let m = meal.as_mut().unwrap();
        for _ in 0..28 {
            m.progress(START, false, 0.125);
        }
        assert_eq!(m.site(), Some(old));
        m.progress(START, false, 0.125);
        assert_eq!(m.target(), None);
        assert_eq!(m.site(), None);
        let released = Reservation::new(START, None, ROOM, Some(m));
        assert!(!released.guarded);
        assert_eq!(released.space.len(), 1);
        Supper::update_grain(&mut meal, &mut food);
        let m = meal.as_mut().unwrap();
        assert!(food.grasp(id, m.point, 0.1).is_none());
        let occupied = Reservation::new(old, None, ROOM, None);
        let blocked = Passage::new(&map, ROOM, &[released, occupied], 0);
        m.progress(START, false, 1.);
        threatened(m, &blocked);
        assert_eq!(m.site(), None);
        m.progress(START, false, 0.125);
        threatened(m, &blocked);
        let new = m.site().unwrap();
        assert!((new - old).len() > 2. * ROOM);
        assert_eq!(m.id, id);
        assert_eq!(food.count, 1);
        let reserved = Reservation::new(START, None, ROOM, Some(m));
        assert!(reserved.guarded);
        assert!(!reserved.space.iter().any(|s| s.b == old));
    }

    #[test]
    fn passing_a_bend_frees_only_the_completed_segment_after_landing() {
        let (_, mut m) = eating();
        let bend = V(1., 0., 0.);
        let site = V(1., 0., 1.);
        m.state = Dining::Carrying {
            path: vec![site, bend],
            progress_from: START,
            stalled: 0.,
        };
        let elapsed = m.eaten;
        m.progress(bend, true, 0.125);
        assert_eq!(m.target(), Some(bend));
        m.progress(bend, false, 0.125);
        assert_eq!(m.target(), Some(site));
        assert_eq!(m.eaten, elapsed);
        let r = Reservation::new(bend, None, ROOM, Some(&m));
        assert!(r.guarded);
        assert_eq!(r.space.len(), 3);
        assert_eq!((r.space[1].a, r.space[1].b), (bend, site));
    }

    #[test]
    fn arrival_releases_the_route_and_finishing_releases_the_site() {
        let map = shelter();
        let (mut food, mut m) = eating();
        let free = Passage::new(&map, ROOM, &[], 0);
        threatened(&mut m, &free);
        let site = m.site().unwrap();
        let travelling = Reservation::new(START, None, ROOM, Some(&m));
        assert!(travelling.guarded && travelling.space.len() >= 3);
        let rival = Passage::new(&map, ROOM, &[travelling], 1);
        assert!(!rival.can_walk(site + V(1., 0., 0.), site, false));
        assert!(!rival.can_swim(site + V(1., 0., 0.), site, false));
        m.progress(site, true, 0.125);
        assert!(m.target().is_some());
        m.progress(site, false, 0.125);
        assert_eq!(m.target(), None);
        assert_eq!(m.site(), Some(site));
        let settled = Reservation::new(site, None, ROOM, Some(&m));
        assert!(settled.guarded);
        assert_eq!(settled.space.len(), 2); // Body and site, no path.
        let (_, mut other) = eating();
        let contested = Passage::new(&map, ROOM, &[settled], 1);
        threatened(&mut other, &contested);
        assert!(other.site().is_none_or(|p| (p - site).len() > 2. * ROOM));

        m.progress(site, false, m.duration);
        let mut meal = Some(m);
        Supper::update_grain(&mut meal, &mut food);
        assert!(meal.is_none());
        assert_eq!(food.count, 0);
        assert_eq!(food.eaten[3], 1);
        let released = Reservation::new(site, None, ROOM, meal.as_ref());
        assert!(!released.guarded);
        assert_eq!(released.space.len(), 1);
        // The former owner's body still takes up room until it moves away.
        let nearby = Passage::new(&map, ROOM, &[released], 1);
        assert_eq!(nearby.traffic.len(), 1);
        let (_, mut next) = eating();
        let moved = Reservation::new(site + V(2., 0., 0.), None, ROOM, meal.as_ref());
        let vacant = Passage::new(&map, ROOM, &[moved], 1);
        threatened(&mut next, &vacant);
        assert_eq!(next.site(), Some(site));
    }
}
