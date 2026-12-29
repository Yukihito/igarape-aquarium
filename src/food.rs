//! A grain remains in the same slot from the surface to the sand or a mouth.
use crate::{
    aquarium::angles::sin_cos,
    fish::Species,
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
};

pub const SLOTS: usize = 30;
const PINCH: usize = 12;
// Unit radii of the food mesh, before the pose scales and tumbles it.
const GRAIN_AXES: V = V(1., 0.58, 0.76);

#[derive(Clone, Copy, Default)]
pub struct Grain {
    pub p: V,
    before: V,
    sink: f32,
    kick: V,
    spin: f32,
    previous_phase: f32,
    notch: V,
    phase: f32,
    radius: f32,
    pub settled: bool,
    claims: u8,
    crowded: bool,
    pub held: bool,
    challenged: bool,
    concealed: bool,
}

// The mouth and the suction field are sampled after collision corrections.
#[derive(Clone, Copy)]
pub struct Mouth {
    pub lips: V,
    pub forward: V,
    pub centre: V,
    pub reach: f32,
    pub gape: f32,
}

#[derive(PartialEq, Debug)]
pub enum Bite {
    Miss,
    Peck,
    Swallow,
}

#[derive(Clone, Copy)]
pub struct Peck {
    pub kind: Species,
    pub fish: usize,
    pub id: usize,
    contact: f32,
    radius: f32,
    notch: V,
}

// Contact can precede the end of a step. Get the jaw, chip and
// swallowed fragment to the lips together. Keep the last part of
// the swallow and slot retirement on the normal tick boundary.
fn strike_phase(blend: f32, contact: f32) -> f32 {
    if contact >= 0.92 {
        return blend;
    }
    let contact = contact.max(0.001);
    if blend < contact {
        0.92 * (blend / contact)
    } else {
        (0.92 + 0.08 * ((blend - contact) / (1. - contact))).min(1_f32.next_down())
    }
}

impl Grain {
    pub fn drifting(&self) -> bool {
        !self.held && !self.settled && !self.concealed && self.p.1 > 0.55
    }

    fn at(mut self, blend: f32) -> Self {
        self.p = self.before.lerp(self.p, blend);
        self.phase = self.previous_phase + (self.phase - self.previous_phase) * blend;
        self
    }

    fn tilt(&self) -> f32 {
        0.28 * self.phase.sin()
    }

    // Approximate the relative path in short chords, then verify the
    // closest point on the actual curved path. Never enlarge the gape.
    fn contact(self, mouth: &impl Fn(f32) -> Mouth, end: Mouth) -> Option<(f32, Mouth)> {
        if self.held || self.concealed {
            return None;
        }
        let gap = self.lip_gap(end);
        // A tetra can move 0.20 in one tick, plus the swing of the
        // snout and the fall of the grain. Reject distant grains cheaply.
        if gap.dot(gap) > 0.5 * 0.5 {
            return None;
        }
        if self.on_target(end) {
            return Some((1., end));
        }
        let mut from = self.at(0.).lip_gap(mouth(0.));
        let mut nearest_sq = gap.dot(gap);
        for i in 0..4 {
            let t = i as f32 * 0.25;
            let to = self.at(t + 0.25).lip_gap(mouth(t + 0.25));
            let delta = to - from;
            let u = (-from.dot(delta) / delta.dot(delta).max(1e-12)).clamp(0., 1.);
            let at = t + 0.25 * u;
            let m = mouth(at);
            let grain = self.at(at);
            if grain.on_target(m) {
                return Some((at, m));
            }
            let gap = grain.lip_gap(m);
            nearest_sq = nearest_sq.min(gap.dot(gap));
            from = to;
        }
        // Keep the timing of a centred strike. If the aim point missed,
        // the lips can still enter the flake off centre or overshoot its
        // near face. Sample only close passes, at 1/128 second intervals.
        // A point inside the mesh is at most 1 + 0.72 radii from
        // the aim point. Leave some margin for the chord approximation.
        if nearest_sq <= (2. * self.radius).powi(2) {
            for i in (0..=16).rev() {
                let t = i as f32 / 16.;
                let m = mouth(t);
                if self.at(t).overlaps_lips(m) {
                    return Some((t, m));
                }
            }
        }
        None
    }

    fn on_target(&self, mouth: Mouth) -> bool {
        self.lip_gap(mouth).len() <= 0.62 * mouth.gape && self.reachable(mouth)
    }

    fn overlaps_lips(&self, mouth: Mouth) -> bool {
        let delta = mouth.lips - self.p;
        if delta.dot(mouth.forward) > 0. || delta.dot(delta) > self.radius * self.radius {
            return false;
        }
        // Undo the Metal pose. Stay inside the intact part of a chipped
        // pellet (the cut plane in water.metal), never its missing edge.
        let local = self.local_vector(delta);
        if local.dot(self.notch) > 0.40 * self.radius {
            return false;
        }
        let q = V(
            local.0 / GRAIN_AXES.0,
            local.1 / GRAIN_AXES.1,
            local.2 / GRAIN_AXES.2,
        );
        q.dot(q) <= self.radius * self.radius && self.reachable(mouth)
    }

    fn local_vector(&self, v: V) -> V {
        let (s, c) = sin_cos(self.phase);
        let (u, h) = sin_cos(self.tilt());
        let x = v.0 * c + v.2 * s;
        V(x * h + v.1 * u, v.1 * h - x * u, v.2 * c - v.0 * s)
    }

    pub fn reachable(&self, mouth: Mouth) -> bool {
        self.in_front_of(mouth.lips, mouth.forward) && self.in_reach(mouth.centre, mouth.reach)
    }

    // Aim the lips at the near face of the flattened grain, not its centre.
    pub fn lip_gap(&self, mouth: Mouth) -> V {
        self.p - mouth.forward * (0.72 * self.radius) - mouth.lips
    }

    // The grain has already advanced this tick. Lead its drift only
    // during the approach, then line the lips up with its actual position.
    pub fn intercept(&self, distance: f32, strike_range: f32) -> V {
        if self.settled || self.held {
            return self.p;
        }
        let seconds = (distance - strike_range).clamp(0., 0.72);
        self.p + (self.p - self.before) * (seconds / crate::aquarium::DT)
    }

    fn chip(&mut self, mouth: Mouth) {
        let f = mouth.forward;
        let side = f.cross(V::UP);
        let twist = (self.phase * 3.7).cos();
        // The core stays on its own trajectory through contact. Only
        // the following steps carry a small impulse away from the fish.
        self.kick = (f + side * (0.28 * twist)) * if self.settled { 0.075 } else { 0.14 };
        if !self.settled && f.1 > 0. {
            // A tap from below can check the fall, never launch it upward.
            self.kick.1 = f.1 * self.sink * 0.68;
        }
        self.spin = 2.8 * twist;
        // Store the fracture plane in the tumbling pellet's local frame.
        self.notch = -self.local_vector(f);
        self.radius *= 0.81 + 0.035 * twist;
        self.sink *= 0.72;
    }

    fn in_front_of(&self, lips: V, forward: V) -> bool {
        (self.p - lips).dot(forward) >= -0.5 * self.radius
    }

    fn in_reach(&self, mouth: V, reach: f32) -> bool {
        (self.p - mouth).len() <= reach + self.radius
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Eater {
    Angel = 1,
    Tetra = 2,
    Shrimp = 4,
}

// Consumed in the simulation, but still on screen until the step ends.
// Reserve the slot so a paused refill cannot overwrite its final approach.
struct Finishing {
    id: usize,
    grain: Grain,
    fish: Option<(Species, usize)>,
    contact: f32,
}

pub struct Food {
    grains: [Option<Grain>; SLOTS],
    rng: Rng,
    // Surface disturbances outlive the grain and stay fixed at the entry point.
    entries: [([f32; 2], f32, f64); crate::abi::SPLASHES],
    pub count: usize,
    finishing: Vec<Finishing>,
    // Completed bites at the displayed tick, in simulation order.
    pending_pecks: Vec<Peck>,
    pub pecks: Vec<Peck>,
    pub bites: Vec<(Species, usize, usize)>,
    #[cfg(test)]
    pub eaten: [usize; 4],
}
impl Default for Food {
    fn default() -> Self {
        Self {
            grains: [None; SLOTS],
            rng: Rng::new(81377),
            entries: Default::default(),
            count: 0,
            finishing: Vec::new(),
            pending_pecks: Vec::new(),
            pecks: Vec::new(),
            bites: Vec::new(),
            #[cfg(test)]
            eaten: [0; 4],
        }
    }
}
impl Food {
    pub fn visible_count(&self) -> usize {
        self.count + self.finishing.len()
    }

    fn vacancies(&self) -> impl Iterator<Item = usize> + use<> {
        // Snapshot the free slots before mutating the grains or RNG.
        let mut free = self.grains.each_ref().map(Option::is_none);
        for f in &self.finishing {
            free[f.id] = false;
        }
        (0..SLOTS).filter(move |&i| free[i])
    }

    pub fn splashes(&self, time: f64) -> [[f32; 4]; crate::abi::SPLASHES] {
        self.entries.map(|([x, z], radius, born)| {
            let age = time - born;
            if radius > 0. && (0.0..1.5).contains(&age) {
                [x, z, age as f32, radius]
            } else {
                [0.; 4]
            }
        })
    }

    pub fn scatter(&mut self, time: f64) -> usize {
        let x = self.rng.range(-0.35, 0.62);
        let mut splashes = 0;
        let mut added = 0;
        for id in self.vacancies().take(PINCH) {
            let p = V(
                x + self.rng.range(-1.00, 1.00),
                self.rng.range(5.03, 5.12),
                self.rng.range(0.48, 1.55),
            );
            let sink = self.rng.range(0.18, 0.58);
            let phase = self.rng.range(0., std::f32::consts::TAU);
            // A pinch contains fines as well as intact pellets.
            let r = self.rng.range(0.029, 0.055);
            let radius = if r < 0.036 { r * 0.68 } else { r };
            self.grains[id] = Some(Grain {
                p,
                before: p,
                sink,
                phase,
                previous_phase: phase,
                radius,
                ..Grain::default()
            });
            // Only a few of the larger impacts in a pinch are distinguishable.
            if radius >= 0.038 && splashes < 4 {
                self.entries.rotate_right(1);
                self.entries[0] = ([p.0, p.2], radius, time);
                splashes += 1;
            }
            added += 1;
        }
        self.count += added;
        added
    }
    // A sinking wafer released just above the sand for close observation.
    pub fn drop_wafer(&mut self, at: V) -> bool {
        let Some(id) = self.vacancies().next() else {
            return false;
        };
        self.grains[id] = Some(Grain {
            p: at,
            before: at,
            radius: 0.051,
            sink: 0.46,
            phase: 1.5,
            previous_phase: 1.5,
            ..Grain::default()
        });
        self.count += 1;
        true
    }
    pub fn grasp(&mut self, id: usize, claws: V, reach: f32) -> Option<f32> {
        if self.pending_pecks.iter().any(|p| p.id == id) {
            return None;
        }
        let grain = self.grains[id].as_mut()?;
        if grain.held || !grain.settled || !grain.in_reach(claws, reach) {
            return None;
        }
        grain.held = true;
        Some(grain.radius)
    }
    pub fn handle(&mut self, id: usize, position: V, radius: f32, concealed: bool) {
        let grain = self.grains[id]
            .as_mut()
            .expect("a held grain stays in its slot");
        grain.p = position;
        grain.radius = radius;
        grain.concealed = concealed;
    }
    pub fn finish_meal(&mut self, id: usize) {
        debug_assert!(self.grains[id].is_some_and(|g| g.held));
        self.consume(id, None, 1.);
        #[cfg(test)]
        {
            self.eaten[3] += 1;
        }
    }
    fn consume(&mut self, id: usize, fish: Option<(Species, usize)>, contact: f32) {
        let grain = self.grains[id]
            .take()
            .expect("a meal consumes a live grain");
        self.finishing.push(Finishing {
            id,
            grain,
            fish,
            contact,
        });
        self.count -= 1;
    }

    pub fn peck_phases(&self, blend: f32) -> impl Iterator<Item = (&Peck, f32)> {
        self.pending_pecks
            .iter()
            .map(move |p| (p, strike_phase(blend, p.contact)))
            .chain(self.pecks.iter().map(move |p| (p, blend + 1.)))
    }

    pub fn pending_bites(
        &self,
        blend: f32,
    ) -> impl Iterator<Item = (Species, usize, usize, f32)> + '_ {
        self.finishing.iter().filter_map(move |f| {
            f.fish
                .map(|(kind, i)| (kind, i, f.id, strike_phase(blend, f.contact)))
        })
    }

    #[cfg(test)]
    pub fn moving_grain(before: V, p: V, radius: f32) -> Self {
        let mut food = Self::default();
        food.grains[0] = Some(Grain {
            before,
            p,
            radius,
            ..Grain::default()
        });
        food.count = 1;
        food
    }

    #[cfg(test)]
    pub fn step(&mut self, dt: f32) {
        self.step_on(dt, |p| crate::habitat::bed(p.0, p.2));
    }
    pub fn step_on(&mut self, dt: f32, height: impl Fn(V) -> f32) {
        self.pecks.clear();
        std::mem::swap(&mut self.pecks, &mut self.pending_pecks);
        self.bites.clear();
        for f in self.finishing.drain(..) {
            if let Some((kind, i)) = f.fish {
                self.bites.push((kind, i, f.id));
            }
        }
        if self.count == 0 {
            return;
        }
        for g in self.grains.iter_mut().flatten() {
            g.claims = 0;
            g.crowded = false;
            g.before = g.p;
            g.previous_phase = g.phase;
            if g.held {
                continue;
            }
            if g.kick.len() > 0.01 {
                g.phase += dt * g.spin;
                g.p = g.p + g.kick * dt;
                g.kick = g.kick * 0.43;
                g.spin *= 0.55;
                if g.settled {
                    g.p.1 = height(g.p) + g.radius * 0.6;
                }
            }
            if !g.settled {
                g.phase += dt * (1.7 + g.sink);
                g.p = g.p + V(g.phase.sin() * 0.12, -g.sink, (g.phase * 0.8).cos() * 0.08) * dt;
                let floor = height(g.p) + g.radius * 0.6;
                if g.p.1 <= floor {
                    g.p.1 = floor;
                    g.settled = true;
                }
            }
        }
    }
    // Limit the crowd aiming at any one grain, while different species may
    // still contest it. Keep following a visible target across ticks.
    pub fn target(
        &mut self,
        who: Eater,
        origin: V,
        range: f32,
        previous: Option<usize>,
        accepts: impl Fn(&Grain) -> bool,
    ) -> Option<(usize, Grain)> {
        let (id, _) = self.candidate(who, origin, range, previous, |g| accepts(g).then_some(0.))?;
        Some((id, self.claim(who, id)))
    }

    pub fn grain(&self, id: usize) -> Option<Grain> {
        self.grains[id]
    }

    // A new approach can cost more than the straight-line distance.
    // None rules out a grain, including one already being followed.
    pub fn candidate(
        &self,
        who: Eater,
        origin: V,
        range: f32,
        previous: Option<usize>,
        approach: impl Fn(&Grain) -> Option<f32>,
    ) -> Option<(usize, f32)> {
        if self.count == 0 {
            return None;
        }
        let mut best = None;
        let mut score = range * range;
        for (id, slot) in self.grains.iter().enumerate() {
            let Some(g) = slot else { continue };
            if g.concealed || g.claims & who as u8 != 0 {
                continue;
            }
            // One continuous challenge per held grain. Only the previous
            // claimant can continue it, even after this tick's claims reset.
            if who == Eater::Tetra && g.challenged && previous != Some(id) {
                continue;
            }
            let gap = g.p - origin;
            let d = gap.dot(gap);
            // Maintain a run already within a body length of its own
            // sinking grain when a neighbouring lane becomes occupied.
            if who == Eater::Tetra
                && g.crowded
                && !(previous == Some(id) && g.drifting() && d < 0.40 * 0.40)
            {
                continue;
            }
            if d > range * range && (previous != Some(id) || who == Eater::Tetra) {
                continue;
            }
            let Some(extra) = approach(g) else { continue };
            let cost = if previous != Some(id) {
                d + extra
            } else if who == Eater::Tetra {
                // Keep a clear run through successive pecks and the
                // transition onto the sand, within sight of the grain.
                d * 0.32 - 0.10
            } else {
                d * 0.60
            };
            if cost < score {
                score = cost;
                best = Some((id, score));
            }
        }
        best
    }

    pub fn claim(&mut self, who: Eater, id: usize) -> Grain {
        let grain = self.grains[id].as_mut().unwrap();
        debug_assert_eq!(grain.claims & who as u8, 0);
        grain.claims |= who as u8;
        if who == Eater::Tetra && grain.held {
            grain.challenged = true;
        }
        let chosen = *grain;
        if who == Eater::Tetra {
            // A schoolmate needs space for the approach and recoil even
            // when aiming at a different grain. At the bed there is no
            // passing underneath. Leave other species free to compete.
            let room = if chosen.settled || chosen.p.1 < 0.55 {
                0.94
            } else {
                0.74
            };
            for other in self.grains.iter_mut().flatten() {
                let delta = other.p - chosen.p;
                other.crowded |= delta.dot(delta) < room * room;
            }
        }
        chosen
    }

    // A passing fish can snap at a sinking flake without reserving a
    // feeding lane or pursuing it across the tank. Ignore the spacing
    // buffer here, but never a held grain or a fragment being chipped.
    pub fn passing_grain(&self, mouth: Mouth) -> Option<usize> {
        let mut best = None;
        let mut closest = 5. * mouth.gape;
        for (id, slot) in self.grains.iter().enumerate() {
            let Some(g) = slot else { continue };
            if !g.drifting() || !g.reachable(mouth) || self.pecks.iter().any(|p| p.id == id) {
                continue;
            }
            let d = g.lip_gap(mouth).len();
            if d < closest {
                closest = d;
                best = Some(id);
            }
        }
        best
    }

    // Check the intended grain first, then flakes actually crossed
    // after collision correction. A reservation is for steering only.
    pub fn strike(
        &mut self,
        aim: Option<usize>,
        kind: Species,
        individual: usize,
        mouth: impl Fn(f32) -> Mouth,
    ) -> Option<(usize, Bite)> {
        debug_assert_ne!(kind, Species::Angel);
        let end = mouth(1.);
        for id in aim
            .into_iter()
            .chain((0..SLOTS).filter(|&id| Some(id) != aim))
        {
            let Some(g) = self.grains[id] else { continue };
            if Some(id) != aim && !g.drifting() {
                continue;
            }
            if let Some((t, m)) = g.contact(&mouth, end) {
                let result = self.bite_at(id, kind, individual, m, t);
                if result != Bite::Miss {
                    return Some((id, result));
                }
            }
        }
        None
    }

    pub fn bite(&mut self, id: usize, kind: Species, individual: usize, mouth: Mouth) -> Bite {
        self.bite_at(id, kind, individual, mouth, 1.)
    }

    fn bite_at(
        &mut self,
        id: usize,
        kind: Species,
        individual: usize,
        mouth: Mouth,
        contact: f32,
    ) -> Bite {
        let who = if kind == Species::Angel {
            Eater::Angel
        } else {
            Eater::Tetra
        };
        let Some(g) = self.grains[id].as_mut() else {
            return Bite::Miss;
        };
        let passing = who == Eater::Tetra && g.drifting();
        let hit = g.at(contact);
        if g.held
            || (g.claims & who as u8 == 0 && !passing)
            || self.pending_pecks.iter().any(|p| p.id == id)
            || self.pecks.iter().any(|p| p.id == id)
        {
            return Bite::Miss;
        }
        // Only the angelfish can draw in a distant pellet. Recheck
        // the tetra's final position after other swimmers have moved it.
        if (who == Eater::Tetra && !hit.on_target(mouth) && !hit.overlaps_lips(mouth))
            || (who == Eater::Angel
                && (!hit.reachable(mouth)
                    || (g.notch != V::default() && !g.in_reach(mouth.lips, 0.063))))
        {
            return Bite::Miss;
        }
        // A wet flake can fold along its short axis. Use the same full
        // jaw excursion as the visible strike, scaled to this individual.
        if g.radius > 1.55 * mouth.gape {
            self.pending_pecks.push(Peck {
                kind,
                fish: individual,
                id,
                contact,
                radius: g.radius,
                notch: g.notch,
            });
            g.chip(mouth);
            return Bite::Peck;
        }
        #[cfg(test)]
        let settled = g.settled;
        self.consume(id, Some((kind, individual)), contact);
        #[cfg(test)]
        {
            self.eaten[match who {
                Eater::Angel => 0,
                Eater::Tetra if !settled => 1,
                Eater::Tetra => 2,
                Eater::Shrimp => 3,
            }] += 1;
        }
        Bite::Swallow
    }
    pub fn sample(&self, blend: f32, poses: &mut [Pose]) {
        let pose = |g: &Grain| {
            let g = g.at(blend);
            Pose {
                pelvic: [g.notch.0, g.notch.1, g.notch.2, 0.],
                center: [g.p.0, g.p.1, g.p.2, g.radius],
                attitude: [g.phase, g.tilt(), 0., 0.],
                ..Pose::default()
            }
        };
        for (out, g) in poses.iter_mut().zip(&self.grains) {
            *out = g.as_ref().map_or_else(Pose::default, pose);
        }
        for peck in &self.pending_pecks {
            let out = &mut poses[peck.id];
            let t = ((strike_phase(blend, peck.contact) - 0.65) / 0.35).clamp(0., 1.);
            out.center[3] += (peck.radius - out.center[3]) * (1. - t);
            let [x, y, z, _] = out.pelvic;
            let V(x, y, z) = peck.notch.lerp(V(x, y, z), t);
            out.pelvic = [x, y, z, 0.];
        }
        for f in &self.finishing {
            poses[f.id] = pose(&f.grain);
            if f.fish.is_none() {
                poses[f.id].center[3] *= 1. - blend;
            }
        }
    }
}
pub fn build(mesh: &mut Mesh, first: usize) {
    for i in 0..SLOTS {
        mesh.ellipsoid(
            V::default(),
            GRAIN_AXES,
            Skin {
                mat: 20,
                animal: (first + i) as i16,
                tint: V(1., 0.87 + (i % 4) as f32 * 0.05, 0.9),
            },
            14,
        );
        // The detached bite is already food in the fish's mouth. Give
        // it geometry without creating another claimable slot.
        let start = mesh.vertices.len();
        mesh.ellipsoid(
            V::default(),
            V(1., 0.56, 0.68),
            Skin {
                mat: 20,
                animal: (first + i) as i16,
                tint: V(1.08, 1.09, 1.),
            },
            8,
        );
        for v in &mut mesh.vertices[start..] {
            v.motion = 1.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aquarium::Aquarium;

    #[test]
    fn refilling_only_uses_empty_slots_and_one_grain_can_be_eaten_once() {
        let mut food = Food::default();
        assert_eq!(food.scatter(0.), 12);
        let first = food.grains[0].unwrap().p;
        assert_eq!(food.scatter(0.), 12);
        assert_eq!(food.scatter(0.), 6);
        assert_eq!(food.scatter(0.), 0);
        assert_eq!((first - food.grains[0].unwrap().p).len(), 0.);
        let (id, grain) = food
            .target(Eater::Tetra, first, 1., None, |_| true)
            .unwrap();
        let mut mouth = Mouth {
            lips: first,
            forward: V::UP,
            centre: first + V::UP,
            reach: 0.1,
            gape: 0.06,
        };
        assert_eq!(food.bite(id, Species::Cardinal, 0, mouth), Bite::Miss);
        mouth.centre = grain.p;
        mouth.lips = grain.p - V::UP * (0.72 * grain.radius);
        assert_eq!(food.bite(id, Species::Cardinal, 0, mouth), Bite::Swallow);
        assert_eq!(food.bite(id, Species::Angel, 0, mouth), Bite::Miss);
        assert_eq!(food.scatter(0.), 0);
        assert_eq!(food.visible_count(), SLOTS);
        food.step(crate::aquarium::DT);
        assert_eq!(food.visible_count(), SLOTS - 1);
        assert_eq!(food.scatter(0.), 1);
        assert_eq!(food.bites, [(Species::Cardinal, 0, id)]);
    }

    #[test]
    fn a_large_grain_chips_then_recoils_and_can_only_be_finished_once() {
        use crate::aquarium::DT;
        for kind in [Species::Cardinal, Species::Rummy] {
            for floor in [0., 2.] {
                let mut food = Food::default();
                assert!(food.drop_wafer(V(0., 2., 0.)));
                food.step_on(DT, |_| floor);
                let mut pecks = 0;
                loop {
                    let g = food.grains[0].unwrap();
                    let mouth = Mouth {
                        lips: g.p - V(0.72 * g.radius, 0., 0.),
                        centre: g.p,
                        forward: V(1., 0., 0.),
                        reach: 0.1,
                        gape: 0.020,
                    };
                    for eater in [Eater::Tetra, Eater::Angel] {
                        assert!(food.target(eater, g.p, 1., None, |_| true).is_some());
                    }
                    let result = food.bite(0, kind, 0, mouth);
                    let large = Mouth {
                        gape: 0.055,
                        ..mouth
                    };
                    assert_eq!(food.bite(0, Species::Angel, 0, large), Bite::Miss);
                    if result == Bite::Swallow {
                        break;
                    }
                    assert_eq!(result, Bite::Peck);
                    assert_eq!(food.visible_count(), 1);
                    assert!(food.grasp(0, g.p, 1.).is_none());
                    let chipped = food.grains[0].unwrap();
                    assert!(chipped.radius < g.radius);
                    assert_eq!(chipped.p, g.p, "a peck must not pull the core to the lips");
                    let mut poses = [Pose::default(); SLOTS];
                    food.sample(0., &mut poses);
                    assert!((poses[0].center[3] - g.radius).abs() < 1e-6);
                    food.step_on(DT, |_| floor);
                    assert_eq!(food.pecks.len(), 1);
                    assert!(food.bites.is_empty());
                    let moved = food.grains[0].unwrap();
                    assert!(moved.p.0 > chipped.p.0);
                    assert_eq!(moved.settled, floor > 0.);
                    food.step_on(DT, |_| floor);
                    pecks += 1;
                    assert!(pecks <= 5);
                }
                assert!(pecks >= 2);
                food.step_on(DT, |_| floor);
                assert_eq!(food.bites, [(kind, 0, 0)]);
                assert_eq!(food.visible_count(), 0);
            }
        }
    }

    #[test]
    fn only_an_angel_can_take_a_grain_from_a_distance() {
        for kind in Species::ALL {
            let mut food = Food::default();
            let p = V(0., 1., 0.);
            assert!(food.drop_wafer(p));
            let angel = kind == Species::Angel;
            let eater = if angel { Eater::Angel } else { Eater::Tetra };
            food.target(eater, p, 1., None, |_| true).unwrap();
            let mouth = Mouth {
                lips: p - V(0.11, 0., 0.),
                centre: p - V(0.08, 0., 0.),
                forward: V(1., 0., 0.),
                reach: 0.12,
                gape: if angel { 0.055 } else { 0.02 },
            };
            let expected = if angel { Bite::Swallow } else { Bite::Miss };
            assert_eq!(food.bite(0, kind, 0, mouth), expected);
            if !angel {
                food.grains[0].as_mut().unwrap().radius = 0.02;
                assert_eq!(food.bite(0, kind, 0, mouth), Bite::Miss);
            }
        }
    }

    #[test]
    fn passing_contact_requires_the_lips_and_does_not_open_a_lane_on_the_bed() {
        let mouth = Mouth {
            lips: V(0., 2., 0.),
            forward: V(1., 0., 0.),
            centre: V(0., 2., 0.),
            reach: 0.12,
            gape: 0.02,
        };
        let moving = |x| Food::moving_grain(V(x, 2.05, 0.), V(x, 1.95, 0.), 0.02);
        let strike = |food: &mut Food| food.strike(None, Species::Rummy, 0, |_| mouth);
        for x in [-0.05, 0.045] {
            assert_eq!(strike(&mut moving(x)), None);
        }
        let mut food = moving(0.0144);
        food.grains[0].as_mut().unwrap().settled = true;
        assert_eq!(strike(&mut food), None);
        food.grains[0].as_mut().unwrap().settled = false;
        assert_eq!(strike(&mut food), Some((0, Bite::Swallow)));
        assert_eq!(strike(&mut food), None);
        assert_eq!(food.visible_count(), 1);
        let phase = |t| food.pending_bites(t).next().unwrap().3;
        assert_eq!(phase(0.), 0.);
        assert!((phase(0.5) - 0.92).abs() < 0.001);
        assert!(phase(1_f32.next_down()) < 1.);
        food.step(crate::aquarium::DT);
        assert_eq!(food.visible_count(), 0);
    }

    #[test]
    fn a_sinking_flake_can_cross_the_lips_without_hitting_the_aim_point() {
        let mouth = Mouth {
            lips: V(0., 2., 0.),
            centre: V(0.05, 2., 0.),
            forward: V(1., 0., 0.),
            reach: 0.12,
            gape: 0.02,
        };
        let mut food = Food::moving_grain(V(0.009, 2.04, 0.), V(0.009, 1.96, 0.), 0.05);
        let g = food.grain(0).unwrap();
        assert!(!g.at(0.).overlaps_lips(mouth) && !g.overlaps_lips(mouth));
        assert!(!g.at(0.5).on_target(mouth));
        assert!(g.at(0.5).overlaps_lips(mouth));
        assert_eq!(
            food.strike(None, Species::Rummy, 0, |_| mouth),
            Some((0, Bite::Peck))
        );
        assert_eq!(food.grain(0).unwrap().p, g.p);
    }

    #[test]
    fn lip_overlap_respects_rotation_the_missing_chip_and_the_direction_of_travel() {
        let mouth = Mouth {
            lips: V::default(),
            centre: V::default(),
            forward: V(1., 0., 0.),
            reach: 0.12,
            gape: 0.02,
        };
        let mut g = Grain {
            radius: 0.05,
            p: V(0.007, 0., 0.042),
            phase: std::f32::consts::FRAC_PI_2,
            ..Grain::default()
        };
        g.before = g.p;
        assert!(!g.at(0.).overlaps_lips(mouth));
        assert!(g.overlaps_lips(mouth));
        g.notch = V(-1., 0., 0.);
        assert!(!g.overlaps_lips(mouth));
        g.notch = V::default();
        g.p = V(-0.007, 0., 0.);
        assert!(!g.overlaps_lips(mouth));
    }

    #[test]
    fn shrimp_can_secure_the_remainder_between_pecks() {
        let mut food = Food::default();
        let p = V(0., 0.03, 0.);
        assert!(food.drop_wafer(p));
        food.step_on(crate::aquarium::DT, |_| 0.);
        let mouth = Mouth {
            lips: food.grains[0].unwrap().p - V(0.036, 0., 0.),
            centre: p,
            forward: V(1., 0., 0.),
            gape: 0.02,
            reach: 0.1,
        };
        food.target(Eater::Tetra, p, 1., None, |_| true).unwrap();
        assert_eq!(food.bite(0, Species::Cardinal, 0, mouth), Bite::Peck);
        food.step_on(crate::aquarium::DT, |_| 0.);
        assert!(food.grasp(0, p, 0.1).unwrap() < 0.051);
        for _ in 0..4 {
            let held = food.grains[0].unwrap().p;
            food.step_on(crate::aquarium::DT, |_| 0.);
            assert_eq!(held, food.grains[0].unwrap().p);
            food.target(Eater::Tetra, p, 1., Some(0), |_| true).unwrap();
            assert_eq!(food.bite(0, Species::Cardinal, 0, mouth), Bite::Miss);
        }
        food.finish_meal(0);
        assert_eq!(food.eaten, [0, 0, 0, 1]);
    }

    #[test]
    fn meals_are_contested_in_midwater_and_cleaned_from_the_sand() {
        let mut aquarium = Aquarium::without_obstacles();
        let mut poses = aquarium.poses(0.);
        let mut last = poses.clone();
        let angels = aquarium.group(crate::fish::Species::Angel);
        let pos = |p: &Pose| V(p.center[0], p.center[1], p.center[2]);
        let mut total = 0;
        // Weaker suction leaves more of the last scatter to the shrimp.
        // Track cleanup for 100 s after the third scatter, checking every step.
        for tick in 0..1600 {
            if [0, 400, 800].contains(&tick) {
                total += aquarium.feed(tick as f64 / 8.);
            }
            aquarium.update(tick as f64 / 8., &mut poses);
            for (i, p) in poses.iter().enumerate() {
                let speed = (pos(p) - pos(&last[i])).len() * 8.;
                assert!(
                    speed < 1.8,
                    "fish {i} jumped at feeding tick {tick}: {speed} {:?} -> {:?}",
                    pos(&last[i]),
                    pos(p)
                );
                if i < angels.start {
                    for large in &poses[angels.clone()] {
                        assert!(
                            (pos(large) - pos(p)).len() > 0.60 * (large.center[3] + p.center[3])
                        );
                    }
                }
            }
            last.copy_from_slice(&poses);
            assert_eq!(
                aquarium.food().count + aquarium.food().eaten.iter().sum::<usize>(),
                total
            );
        }
        assert!(
            aquarium.food().eaten.iter().all(|&n| n > 0),
            "{:?}",
            aquarium.food().eaten
        );
        assert_eq!(aquarium.food().count, 0);
    }
}
