//! Walking legs trail between supports. The abdomen keeps its own rowing rhythm.
use super::{LEGS, Pose, RefugeMap, Swim, V, ground_foot, hip, smooth, world_point, world_vector};

impl Swim {
    fn sense(&mut self, map: &RefugeMap, pose: &Pose, dt: f32) {
        let scale = pose.center[3];
        let body = world_point(V(0.06, 0.16, 0.), pose);
        let lateral = world_vector(V(0., 0., 1.), pose);
        let speed = (self.end - self.start.track).len() / (self.duration * scale);
        for (activity, side) in self.probing.iter_mut().zip([-1., 1.]) {
            let out = lateral * side;
            let foot = body + out * (0.24 * scale);
            let gap = (foot.1 - map.floor.height(foot)) / scale;
            let near = if map.beside_surface(body, out, scale) {
                1.
            } else {
                smooth((0.65 - gap) / 0.40)
            };
            // Let a short run of searching movements outlast a passing blade.
            let target = near * smooth(speed / 0.70);
            let rate = if target > *activity { 13. } else { 5. };
            *activity += (target - *activity) * (1. - (-rate * dt).exp());
        }
    }

    pub(super) fn feet(
        &mut self,
        map: &RefugeMap,
        pose: &Pose,
        phase: f32,
        dt: f32,
    ) -> ([V; LEGS], [f32; LEGS]) {
        self.sense(map, pose, dt);
        let elapsed = self.elapsed;
        let remaining = self.duration - elapsed;
        let launch = elapsed < remaining;
        let scale = pose.center[3];
        // Use the exact final body coordinates even across a triangle edge.
        let landing = if remaining == 0. {
            V(pose.center[0], 0., pose.center[2])
        } else {
            self.end
        };
        let mut fold = [0.; LEGS];
        let toes = std::array::from_fn(|i| {
            let pair = (i % 3) as f32;
            let side = hip(i).2.signum();
            let seed = phase + side * 1.21 + pair * 2.32;
            // Rear feet push off last. Forward feet reach for a foothold
            // first. Keep contacts fixed in tank space until each release.
            let order = if launch { pair } else { 2. - pair };
            let delay = 0.035 + 0.050 * order + 0.031 * seed.sin();
            let free = (elapsed.min(remaining) - delay) / self.duration.min(3.0);
            let lift = smooth(free / 0.12);
            let sweep = smooth(free / (0.19 + 0.024 * seed.cos()));
            let probe = self.probing[i / 3];
            fold[i] = sweep * (1. - 0.32 * probe);
            let tip = world_point(trailing(i, elapsed, seed, probe), pose);
            if sweep == 1. {
                return tip;
            }
            let anchor = if launch {
                self.start.toes[i]
            } else {
                ground_foot(&map.floor, i, landing, pose.attitude[0], scale)
            };
            if lift == 0. {
                return anchor;
            }
            // Lift clear before sweeping aft. Reverse that arc on approach.
            let mut toe = anchor.lerp(tip, sweep);
            toe.1 = anchor.1 + (tip.1 - anchor.1) * lift;
            toe.1 = toe.1.max(map.floor.height(toe) + 0.003 * scale);
            toe
        });
        (toes, fold)
    }
}

fn trailing(i: usize, elapsed: f32, seed: f32, probe: f32) -> V {
    let h = hip(i);
    let pair = (i % 3) as f32;
    let drift = elapsed * (3.7 + 0.55 * seed.sin()) + seed;
    // Short, offset reaches rather than a second continuous paddling cycle.
    let burst = smooth(0.52 + 0.63 * (1.63 * drift).sin());
    let beat = elapsed * (19. + 2.6 * seed.cos()) + seed + 0.68 * drift.sin();
    let reach = probe * (0.26 + 0.74 * burst) * (0.5 + 0.5 * beat.sin());
    V(
        h.0 - 0.145 - 0.050 * pair + 0.024 * drift.sin() + 0.125 * reach,
        0.026 + 0.029 * pair + 0.018 * drift.cos() - 0.060 * reach,
        h.2.signum() * (0.097 + 0.013 * pair + 0.018 * (drift * 1.3).sin() + 0.048 * reach),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        habitat::bed,
        mesh::{Mesh, Skin},
    };

    #[test]
    fn only_the_near_side_reaches_repeatedly_past_a_leaf() {
        let mut mesh = Mesh::default();
        let y = bed(0., 0.);
        mesh.patch(2, 2, |u, v| {
            let p = V(u - 0.5, y + 0.36 + v * 0.45, 0.21);
            Skin::new(4, V::UP).v(p, V::UP, u, v, 0.)
        });
        let map = RefugeMap::from_mesh(&mesh);
        let mut pose = Pose {
            center: [0., y + 0.54, 0., 0.5],
            ..Pose::default()
        };
        let mut trip = Swim {
            start: Default::default(),
            end: V(1.6, 0., 0.),
            elapsed: 1.,
            duration: 4.,
            height: 0.54,
            probing: [0.; 2],
        };
        let dt = 1. / 32.;
        let mut last = trip.feet(&map, &pose, 0., dt).0;
        let mut travel = [0.; LEGS];
        for _ in 0..48 {
            trip.elapsed += dt;
            let toes = trip.feet(&map, &pose, 0., dt).0;
            for i in 0..LEGS {
                travel[i] += (toes[i] - last[i]).len();
            }
            last = toes;
        }
        for i in 0..3 {
            assert!(
                travel[i] > 0.03 && travel[i + 3] > 2. * travel[i],
                "{travel:?}"
            );
        }
        pose.center[1] += 0.65;
        for _ in 0..24 {
            trip.sense(&map, &pose, dt);
        }
        assert!(trip.probing[1] < 0.05);
    }
}
