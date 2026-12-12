//! Paired fans. Keep the roots on the last body rings behind the operculum.
use super::{Fish, Mesh, Skin, Species, V, flank};

// At station the fish sculls. A fast glide folds the fins, but actively
// braking opens both even before the forward speed has fallen.
pub(super) fn spread(kind: Species, speed: f32, brake: f32) -> f32 {
    let cruise = match kind {
        Species::Cardinal => 0.52,
        Species::Rummy => 0.63,
        Species::Angel => 0.34,
    };
    let glide = (speed / cruise).clamp(0., 1.);
    let idle = 0.44 * (1. - glide * glide * (3. - 2. * glide));
    idle + (1. - idle) * brake
}

pub(super) fn build(mesh: &mut Mesh, id: usize, fish: Fish) {
    let (length, height) = match fish.kind {
        Species::Cardinal => (0.207, 0.034),
        Species::Rummy => (0.221, 0.035),
        Species::Angel => (0.288, 0.065),
    };
    let skin = Skin {
        mat: 8,
        animal: id as i16,
        tint: V(fish.kind.material() as f32, 2., fish.phase),
    };
    for side in [-1., 1.] {
        mesh.patch(16, 9, |u, v| {
            let t = 0.64 - 0.019 * u;
            let (h, w, mid) = flank(t, fish.kind);
            let y = -0.11 * h - height * u;
            let z = w * (1. - (y / h).powi(2)).sqrt();
            let root = V(t - 0.51, mid + y, side * z * 0.986);
            // A longer leading lobe and a rounded, receding trailing edge.
            let radius = v
                * length
                * (1. - 0.97 * (u - 0.34).powi(2) - 0.18 * u.powi(5) - 0.15 * (1. - u).powi(9));
            // Metal fans this folded ray out from x + radius.
            let point = root - V(radius, 0., 0.);
            skin.v(point, V(0., 0., side), u, v, radius)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aquarium::Aquarium;

    #[test]
    fn spread_distinguishes_coasting_holding_and_braking() {
        for kind in Species::ALL {
            let coast = spread(kind, 0.8, 0.);
            let hold = spread(kind, 0., 0.);
            let brake = spread(kind, 0.8, 1.);
            assert!(coast < hold && hold < brake);
            assert_eq!(brake, 1.);
        }
    }

    #[test]
    fn every_fish_has_two_mirrored_fans_with_fixed_roots() {
        let tank = Aquarium::without_obstacles();
        let mut mesh = Mesh::default();
        tank.build_translucent_fins(&mut mesh);
        for kind in Species::ALL {
            for id in tank.group(kind) {
                let fins: Vec<_> = mesh
                    .vertices
                    .iter()
                    .filter(|v| v.animal == id as f32 && v.tint.1 == 2.)
                    .collect();
                let (left, right) = fins.split_at(fins.len() / 2);
                assert!(!left.is_empty());
                for (a, b) in left.iter().zip(right) {
                    assert_eq!(a.uv, b.uv);
                    assert_eq!(a.p, V(b.p.0, b.p.1, -b.p.2));
                    assert!(a.n.2 < 0. && b.n.2 > 0.);
                    let [u, v] = a.uv;
                    assert_eq!(a.motion == 0., v == 0.);
                    assert!((a.p.0 + a.motion - (0.13 - 0.019 * u)).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn poses_carry_both_directions_of_turn_and_active_braking() {
        let mut tank = Aquarium::without_obstacles();
        let mut ranges = [[0_f32; 3]; Species::ALL.len()];
        for tick in 1..=8 * 45 {
            let poses = tank.poses(tick as f64 / 8.);
            for kind in Species::ALL {
                let r = &mut ranges[kind as usize];
                for p in &poses[tank.group(kind)] {
                    let [_, _, rate, spread] = p.breathing;
                    assert!((0.0..=1.).contains(&spread));
                    r[0] = r[0].min(rate);
                    r[1] = r[1].max(rate);
                    r[2] = r[2].max(spread);
                }
            }
        }
        for [left, right, brake] in ranges {
            assert!(left < -0.5 && right > 0.5 && brake > 0.65);
        }
    }
}
