//! Shared roadside habitat for woody cover and the grass in its gaps.
use super::{BROADLEAF, EDGE, Mesh, Rng, Spray, V, ease, foot, hill, leaves, noise, route};

const SPACING: f32 = 0.48;

// The cut bank brings scrub forward. Above the washout the grass reaches
// further inland. Correlate the front of each stand with its interior, but
// let smaller pockets of light break through even behind the first shrubs.
fn cover(s: f32, d: f32, z: f32) -> f32 {
    let wash = if s > 0. {
        ease(1. - (z + 5.5).abs() / 3.6)
    } else {
        0.
    };
    let edge = 4.25 + 1.35 * noise(z * 0.21, s * 7.) + 1.65 * wash - 0.55 * hill(s, z);
    let stand = noise(z * 0.22 + 6.3 * s, s * d * 0.31);
    let pocket = noise(z * 0.64, s * d * 0.72);
    ease((d - edge + 1.3) / 1.9) * ease(0.52 + 0.89 * stand + 0.39 * pocket)
}

pub(super) fn bamboo(s: f32, d: f32, z: f32) -> f32 {
    noise(d * s * 0.61, z * 0.44)
}

pub(super) fn shrub(s: f32, k: i32, rng: &mut Rng, sites: &mut Rng, roots: &mut Vec<V>) -> Spray {
    let station = k as f32 + rng.f();
    let mut z = station;
    let mut d = rng.range(3.35, 10.5);
    let mut best = 0.;
    for i in 0..3 {
        let (u, v) = if i == 0 {
            (d, z)
        } else {
            (
                sites.range(3.35, 10.5),
                (station + sites.range(-2.4, 2.4)).clamp(-60., 60.),
            )
        };
        let score = cover(s, u, v) + sites.range(-0.34, 0.12);
        // Test in metres after the road bends, particularly on the
        // compressed inside of the curve. Crowns can still overlap.
        let p = route::Section::at(v).point(V(s * (EDGE + u), 0., v));
        if score > best
            && roots
                .iter()
                .all(|q| (q.0 - p.0).powi(2) + (q.2 - p.2).powi(2) >= SPACING * SPACING)
        {
            (d, z, best) = (u, v, score);
        }
    }
    if best > 0. {
        roots.push(route::Section::at(z).point(foot(s, d, z)));
    }
    // Size varies by cohort even within a dense stand.
    let cohort = noise(z * 0.37, d * s * 0.42 + 5.25);
    let h = (0.49 + (0.85 + 0.56 * cohort) * cover(s, d, z)) * rng.range(0.63, 1.28);
    Spray {
        base: foot(s, d, z) - V::UP * 0.12,
        stem: V(rng.range(-0.34, 0.34) * h, h, 0.),
        width: h * 1.26 * f32::from(best > 0.),
        tile: BROADLEAF,
        tint: V(0.75, 0.85, 0.88) * rng.range(0.73, 1.07),
    }
}

pub(super) fn meadow(m: &mut Mesh) {
    // Low shoots carry the meadow into the light gaps between shrubs.
    // Keep their random stream independent of the distant tree line.
    let mut meadow = Rng::new(4167);
    for s in [-1., 1.] {
        for _ in 0..1850 {
            let z = meadow.range(-20., 20.);
            let d = meadow.range(5., 12.8);
            let open = 1. - cover(s, d, z);
            if meadow.f() > open {
                continue;
            }
            let patch = bamboo(s, d, z);
            let h = (0.43 + 0.18 * patch) * meadow.range(0.7, 1.48);
            let spray = Spray {
                base: foot(s, d, z) - V::UP * (h * 0.13),
                stem: V(0.16, 1., -0.12) * h,
                width: h * 1.46,
                tile: if meadow.f() < 0.41 + 0.7 * patch {
                    3
                } else {
                    1
                },
                tint: V(0.95, 0.89, 0.96) * meadow.range(0.69, 1.07),
            };
            leaves(m, &mut meadow, spray);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_have_clearings_but_roots_keep_their_spacing_even_on_the_bend() {
        for s in [-1., 1.] {
            let mut plants = Vec::new();
            super::super::undergrowth(&mut plants, s);
            let mut roots: Vec<V> = Vec::new();
            let mut bins = [0; 18];
            for shrub in plants
                .iter()
                .filter(|p| p.tile == BROADLEAF && p.width > 0.)
            {
                let z = shrub.base.2;
                let p = route::Section::at(z).point(shrub.base);
                assert!(
                    roots
                        .iter()
                        .all(|q| V(p.0 - q.0, 0., p.2 - q.2).len() >= SPACING)
                );
                roots.push(p);
                if (-18.0..18.).contains(&z) {
                    bins[((z + 18.) / 2.) as usize] += 1;
                }
            }
            assert!(bins.iter().any(|&count| count < 8));
            assert!(bins.iter().any(|&count| count > 12));
        }
    }
}
