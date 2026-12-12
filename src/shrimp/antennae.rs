//! Independent casts and holds for the long antenna and short antennule on
//! each side. Angles advance on the walking clock, never on the draw clock.
use super::gait::{world_point, world_vector};
use crate::{
    abi::{FEELER_NODES, FEELERS},
    habitat::Floor,
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
};
use std::f32::consts::{PI, TAU};

const LINKS: usize = FEELER_NODES - 1;
fn side(slot: usize) -> f32 {
    if slot < 2 { -1. } else { 1. }
}
fn short(slot: usize) -> bool {
    slot % 2 == 1
}

pub(super) fn build(mesh: &mut Mesh, skin: Skin, owner: usize, slot: usize) {
    let (reach, rise, span) = if short(slot) {
        (0.43, 0.12, 0.14)
    } else {
        (0.89, 0.25, 0.30)
    };
    // Keep the old bind coordinates and pigment seed. The normal lanes
    // carry ring coordinates so Metal can rebuild the tube around the curve.
    mesh.patch(7, LINKS, |u, t| {
        let phase = PI * 0.85 * t;
        let s = side(slot);
        let centre = V(
            0.334 + reach * t,
            0.249 + rise * phase.sin() - 0.044 * t,
            s * (0.030 + t * span),
        );
        let axis = V(reach, rise * PI * 0.85 * phase.cos() - 0.044, s * span).unit();
        let down = axis.cross(V(0., 0., 1.)).unit();
        let (sin, cos) = (TAU * u).sin_cos();
        let radius = 0.0046 * (1. - 0.74 * t);
        let bind = centre + (down * cos + axis.cross(down) * sin) * radius;
        let mut v = skin.v(bind, V(cos, sin, 0.), s * 0.75 + rise, t, radius);
        v.jaw_gill = [(owner * FEELERS + slot) as f32, (t * LINKS as f32).round()];
        v
    });
}

// Outward angle, elevation and extra curl at the distal end, in radians.
#[derive(Clone, Copy, Default)]
pub(super) struct Bend {
    base: V,
    tip: V,
}

struct Probe {
    rng: Rng,
    target: V,
    intent: V,
    wait: f32,
}

pub(super) struct Search([Probe; FEELERS]);
impl Search {
    pub fn new(id: u32) -> Self {
        Self(std::array::from_fn(|slot| {
            let key = u64::from(id) * FEELERS as u64 + slot as u64;
            let mut rng = Rng::new(0xbd74_2ab5_96e4_f131 ^ key.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let target = V(
                rng.range(0.24, 0.74),
                rng.range(-0.12, 0.18),
                rng.range(-0.24, 0.24),
            );
            Probe {
                wait: rng.range(0.1, 0.95),
                intent: target,
                target,
                rng,
            }
        }))
    }
    pub fn initial(&self) -> [Bend; FEELERS] {
        self.0.each_ref().map(|p| Bend {
            base: p.target,
            tip: p.target,
        })
    }
    pub fn advance(
        &mut self,
        previous: [Bend; FEELERS],
        dt: f32,
        turn: f32,
        walk: f32,
        swim: f32,
        feed: f32,
    ) -> [Bend; FEELERS] {
        std::array::from_fn(|i| {
            let p = &mut self.0[i];
            let small = short(i);
            p.wait -= dt;
            if p.wait <= 0. {
                // Mix brief rechecks with wider sweeps and longer holds.
                let rng = &mut p.rng;
                let angle = if rng.f() < 0.28 {
                    p.target.0 + rng.range(-0.25, 0.25)
                } else if p.target.0 > 0.65 {
                    rng.range(0.10, 0.52)
                } else {
                    rng.range(0.68, 1.30)
                };
                p.target = V(
                    angle.clamp(0.08, 1.32),
                    rng.range(-0.33, 0.27),
                    rng.range(-0.38, 0.43),
                );
                p.wait += rng.range(0.42, 1.65) * if small { 0.65 } else { 1. };
            }
            // Ease into a new cast before loading the flexible shaft.
            p.intent = p.intent.lerp(p.target, 1. - (-16. * dt).exp());
            let mut aim = p.intent;
            // The inside antenna opens into a turn. The outside one reaches
            // forward. Keep a long lookout while the shorter pair checks food.
            aim.0 = (aim.0 + side(i) * turn * 0.30 - 0.12 * walk).clamp(0.08, 1.44);
            if small {
                aim.0 *= 0.69;
                aim.1 += 0.18;
                aim = aim.lerp(V(0.13 + 0.32 * aim.0, -0.26 + 0.36 * aim.1, aim.2), feed);
            } else {
                aim.0 += 0.16 * feed;
                aim.1 -= 0.08 * feed;
            }
            aim = aim.lerp(V(0.23, 0.06, 0.03), 0.86 * swim);
            let old = previous[i];
            let rate = if small { 17. } else { 10. };
            let base = old.base.lerp(aim, 1. - (-rate * dt).exp());
            let tip = old.tip.lerp(base, 1. - (-0.52 * rate * dt).exp());
            Bend { base, tip }
        })
    }
}

impl Bend {
    pub fn sample(
        self,
        next: Self,
        blend: f32,
        slot: usize,
        pose: &Pose,
        floor: &Floor,
    ) -> [[f32; 4]; FEELER_NODES] {
        let base = self.base.lerp(next.base, blend);
        let tip = self.tip.lerp(next.tip, blend);
        let small = short(slot);
        let s = side(slot);
        let step = if small { 0.50 } else { 1.04 } / LINKS as f32;
        let root = if small {
            V(0.334, 0.252, s * 0.029)
        } else {
            V(0.334, 0.248, s * 0.038)
        };
        let mut directions = [V::default(); LINKS];
        for (j, d) in directions.iter_mut().enumerate() {
            let t = (j as f32 + 0.5) / LINKS as f32;
            let aim = base.lerp(tip, t * t * (3. - 2. * t));
            let spread = (aim.0 + aim.2 * t * t).max(0.04);
            let yaw = s * (0.22 + (spread - 0.22) * (1. - (-12. * t).exp()));
            let pitch = aim.1 + (if small { 0.43 } else { 0.62 }) * (1. - 2. * t);
            let (sy, cy) = yaw.sin_cos();
            let (sp, cp) = pitch.sin_cos();
            *d = V(cy * cp, sp, sy * cp);
        }
        contour(root, step, directions, pose, floor)
    }
}

// A tip touching a stone deflects the shaft well before the point of
// contact. Spread the required rise along the links, weighted toward the
// flexible tip. Recheck the actual surface as the horizontal reach changes.
fn contour(
    root: V,
    step: f32,
    directions: [V; LINKS],
    pose: &Pose,
    floor: &Floor,
) -> [[f32; 4]; FEELER_NODES] {
    let scale = pose.center[3];
    let up = V(
        world_vector(V(1., 0., 0.), pose).1,
        world_vector(V::UP, pose).1,
        world_vector(V(0., 0., 1.), pose).1,
    );
    let mut nodes = [[0.; 4]; FEELER_NODES];
    nodes[0] = [root.0, root.1, root.2, 0.];
    let mut lift = 0.;
    for _ in 0..7 {
        let mut p = root;
        let mut gain = 0.;
        let mut correction = 0_f32;
        for (j, &d) in directions.iter().enumerate() {
            let weight = 0.30 + 1.40 * (j as f32 + 0.5) / LINKS as f32;
            let link = if lift > 0. {
                let y = d.dot(up);
                let h = (y + lift * weight).min(0.97);
                (d - up * y).unit() * (1. - h * h).sqrt() + up * h
            } else {
                d
            };
            // Half a link can span a chip's crown near the tip.
            for _ in 0..2 {
                gain += weight * step * scale * 0.5;
                p = p + link * (0.5 * step);
                let q = world_point(p, pose);
                let gap = floor.height(q) + 0.012 * scale - q.1;
                correction = correction.max(gap / gain);
            }
            nodes[j + 1] = [p.0, p.1, p.2, 0.];
        }
        if correction < 0.0001 {
            break;
        }
        lift += correction;
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1. / 32.;

    #[test]
    fn long_feelers_pause_independently_and_the_tips_follow() {
        let mut search = Search::new(0);
        let mut state = search.initial();
        let mut casting = [false; 2];
        for _ in 0..32 * 12 {
            let before = state;
            state = search.advance(before, DT, 0., 0., 0., 0.);
            let motion = [0, 2].map(|i| (state[i].base - before[i].base).len());
            for i in 0..2 {
                let bend = state[2 * i];
                casting[i] |= motion[i] > 0.03
                    && motion[1 - i] < 0.001
                    && (bend.base - bend.tip).len() > 0.10;
            }
        }
        assert_eq!(casting, [true, true]);
    }

    #[test]
    fn steering_feeding_and_swimming_change_the_same_cast() {
        let run = |turn, swim, feed| {
            let mut search = Search::new(2);
            let mut state = search.initial();
            for _ in 0..32 {
                state = search.advance(state, DT, turn, 0., swim, feed);
            }
            state
        };
        let left = run(-1., 0., 0.);
        let right = run(1., 0., 0.);
        assert!(left[0].base.0 > right[0].base.0 && left[2].base.0 < right[2].base.0);
        let idle = run(0., 0., 0.);
        let meal = run(0., 0., 1.);
        let swim = run(0., 1., 0.);
        for i in [0, 2] {
            assert!(meal[i].base.0 > idle[i].base.0);
            assert!(meal[i + 1].base.1 < idle[i + 1].base.1);
            assert!(swim[i].base.0 < 0.42);
        }
    }

    #[test]
    fn a_sloping_root_deflects_the_tip_without_moving_the_socket_or_stretching() {
        let mut mesh = Mesh::default();
        crate::habitat::build(&mut mesh);
        let sand = Floor::new(&Mesh::default());
        let floor = Floor::new(&mesh);
        let pose = Pose {
            center: [
                1.35,
                crate::habitat::sand_height(1.35, 2.21) + 0.01,
                2.21,
                0.65,
            ],
            attitude: [0., -0.14, 0., 0.],
            ..Pose::default()
        };
        let target = V(0.10, -0.24, 0.);
        let bend = Bend {
            base: target,
            tip: target,
        };
        let sample = |f: &Floor| {
            bend.sample(bend, 0., 0, &pose, f)
                .map(|[x, y, z, _]| V(x, y, z))
        };
        let flat = sample(&sand);
        let curved = sample(&floor);
        let q = world_point(flat[LINKS], &pose);
        assert!(q.1 < floor.height(q) - 0.03, "{q:?} vs {}", floor.height(q));
        assert_eq!(flat[0], curved[0]);
        assert!(curved[LINKS].1 > flat[LINKS].1 + 0.05);
        for link in curved.windows(2) {
            assert!(((link[1] - link[0]).len() - 1.04 / LINKS as f32).abs() < 1e-6);
            for p in [link[0].lerp(link[1], 0.5), link[1]] {
                let q = world_point(p, &pose);
                assert!(q.1 > floor.height(q));
            }
        }
    }
}
