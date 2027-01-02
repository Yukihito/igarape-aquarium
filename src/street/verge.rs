// A short cut into the hill on the west, an eroded grass shoulder on the east.
// Construct in road coordinates first so that the far fields follow the bend.
use super::{EDGE, Mesh, NZ, Rng, STEP, Skin, TAU, V, WHITE, ease, height, noise, rod, route};
use crate::scene::Material as Mat;

mod crown;
mod herbs;
mod kerb;
mod pruning;
mod sapling;
mod skylight;
mod washout;
use pruning::Pruner;

fn hill(s: f32, z: f32) -> f32 {
    if s > 0. {
        return 0.;
    }
    ease((z + 15.8) / 5.1) * ease((2.45 - z) / 5.9)
}

pub(super) fn soil(s: f32, d: f32, z: f32) -> f32 {
    let foot = (d - 0.2).max(0.);
    let slope = hill(s, z);
    let bank = (1. - (-0.46 * foot).exp()) * (2.48 + 0.43 * noise(d * 0.59, z * 0.53));
    let rough = 0.019 * noise(d * 9., z * 9.)
        + 0.06 * noise(d * 2., z * 2.)
        + 0.14 * noise(d * 0.49, z * 0.55);
    let land =
        0.076 + (slope * bank + rough * ease(foot * 2.4) + 0.17 * ease(foot * 0.72)).max(-0.049);
    if s > 0. && (-7.58..=-3.42).contains(&z) && d < 1.35 {
        let reach = 0.84 + 0.39 * noise(z * 2.1, d) + 0.1 * noise(z * 8., d * 4.);
        let rise = ease(
            d / reach
                + ease(((z + 5.5).abs() - 1.6) / 0.47) * ease(d * 8.)
                + 0.09 * noise(d * 7., z * 7.) * ease(d * 6.),
        );
        let y = height(EDGE, z);
        return y + (land - y) * rise;
    }
    // Bury the soil under the rolled nose, otherwise a sliver of earth
    // protrudes above the concrete on the traffic side of the radius.
    land - 0.032 * (1. - ease(d / 0.075))
}

pub(super) fn shoulder(m: &mut Mesh, s: f32) {
    let start = m.vertices.len();
    let skin = Mat::Soil.skin(WHITE);
    // Meet the actual edge vertices at the washout, including their Z spacing.
    let mut stations: Vec<_> = (-132..-22).map(|k| k as f32 * 0.5).collect();
    stations.extend((0..=NZ).map(|k| k as f32 * STEP - 11.));
    stations.extend((23..=132).map(|k| k as f32 * 0.5));
    m.grid(56, stations.len() - 1, |i, j| {
        let d = if i <= 32 {
            i as f32 * 0.05
        } else {
            1.6 + 0.12 * (i - 32) as f32 + 0.022 * ((i - 32) * (i - 32)) as f32
        };
        let z = stations[j];
        let y = soil(s, d, z);
        let dx = s * (soil(s, d - 0.03, z) - soil(s, d + 0.03, z));
        let dz = soil(s, d, z - 0.03) - soil(s, d, z + 0.03);
        let p = V(s * (EDGE + d), y, z);
        skin.v(p, V(dx, 0.06, dz).unit(), d + 0.45 * y, z, hill(s, z))
    });
    let mut rng = Rng::new(321);
    for k in -65i32..=65 {
        if s > 0. && (-7..=-4).contains(&k) {
            continue;
        }
        let kerb = Mat::Curb.skin(V(0.65, 0.635, 0.59) * rng.range(0.87, 1.02));
        let top = 0.086 + rng.range(-0.003, 0.003);
        kerb::block(m, kerb, s, k as f32, top);
    }
    if s > 0. {
        washout::remnants(m);
    }
    route::follow(m, start);
}

fn foot(s: f32, d: f32, z: f32) -> V {
    V(s * (EDGE + d), soil(s, d, z), z)
}

// Start all branchlets on real twigs, then draw the alpha-tested leaves in
// one contiguous range so only these faces have to sample alpha in the sun pass.
#[derive(Clone, Copy)]
struct Spray {
    base: V,
    stem: V,
    width: f32,
    tile: u8,
    tint: V,
}

// On street vegetation the two unused animation channels locate one
// shared wind sample per shoot, even across separate leaf and stem meshes.
fn wind_anchor(p: V) -> [f32; 2] {
    // Courtyard and horizon trees already have world coordinates.
    // They lie outside the wind grid and need no bend in the road.
    if p.2.abs() > 24. || p.0.abs() > 16. {
        return [p.0, p.2];
    }
    let p = route::Section::at(p.2).point(p);
    [p.0, p.2]
}

#[derive(Clone, Copy)]
enum Grain {
    Leader(V),
    Fork { parent_radius: f32 },
    Along,
}

// Carry the fibre direction times the local radius in the static UV and
// motion channels. A single growth axis can span several bent sections.
fn wood(m: &mut Mesh, skin: Skin, a: V, b: V, r: f32, end: f32, grain: Grain) {
    let axis = (b - a).unit();
    let x = axis
        .cross(if axis.1.abs() > 0.9 {
            V(1., 0., 0.)
        } else {
            V::UP
        })
        .unit();
    let y = axis.cross(x);
    let grain_axis = match grain {
        Grain::Leader(growth) => growth.unit(),
        _ => axis,
    };
    let near = a.2.abs() < 15. && a.0.abs() < 10.;
    let sides = if near && r > 0.08 {
        28
    } else if r > 0.03 {
        12
    } else {
        6
    };
    let length = (b - a).len();
    let rows = if near && r > 0.03 {
        let step = if matches!(grain, Grain::Fork { .. }) {
            0.035
        } else {
            0.095
        };
        (length / step).ceil().max(1.) as usize
    } else {
        1
    };
    m.grid(sides, rows, |i, j| {
        let t = j as f32 / rows as f32;
        let angle = TAU * (i % sides) as f32 / sides as f32;
        let radial = x * angle.cos() + y * angle.sin();
        let radius = r + t * (end - r);
        // Flare into the parent trunk, tapering to the original branch
        // within a few centimetres. The slope rounds the shading as well.
        let (flare, slope) = if let Grain::Fork { parent_radius } = grain {
            let span = (parent_radius + 2.4 * r).min(length).max(0.001);
            let u = (1. - t * length / span).max(0.);
            let swell = r * (0.72 - radial.1 * 0.23);
            (swell * u * u, 2. * swell * u / span)
        } else {
            (0., 0.)
        };
        let p = a.lerp(b, t) + radial * (radius + flare);
        // Break up straight silhouettes under grazing light. Keep the
        // collars and the saw cuts where the pruning pass placed them.
        let ridge = if rows > 1 {
            let q = p * 13.;
            noise(q.0 + q.1 * 0.32, q.2 - q.1 * 0.24) * radius.min(0.12) * 0.053
        } else {
            0.
        };
        let fibre = grain_axis * radius.max(0.001);
        let n = (radial + axis * slope).unit();
        skin.v(p + radial * ridge, n, fibre.0, fibre.1, fibre.2)
    });
}

fn tree(
    m: &mut Mesh,
    rng: &mut Rng,
    sprays: &mut Vec<Spray>,
    pruning: &mut Pruner,
    p: V,
    h: f32,
    lean: V,
) {
    let bark = Mat::Bark.skin(V(0.39, 0.35, 0.28) * rng.range(0.77, 1.04));
    let r = h * 0.028;
    // Keep a continuous leader. Secondary limbs leave it at different
    // heights and turn back up towards the light after reaching sideways.
    let sway = V(rng.range(-0.33, 0.34), 0., rng.range(-0.28, 0.28));
    let leader = |t: f32| p + V::UP * (t * h) + lean * (t * 1.24) + sway * (t * 5.7).sin();
    let growth = leader(0.88) - p;
    let radius = |u: f32| r * (1.04 - 0.99 * u + 0.43 * ease(1. - u * 9.));
    let mut top = 0.88;
    for j in 0..11 {
        let t = j as f32 * 0.08;
        let base = leader(t) - V::UP * if j == 0 { 0.2 } else { 0.029 };
        if !pruning.limb(
            m,
            bark,
            [base, leader(t + 0.08)],
            [radius(t), radius(t + 0.08)],
            Grain::Leader(growth),
        ) {
            top = t;
            // An older cut at the collar of a road-facing limb, below
            // the more recent reduction of the leader.
            let joint = (t - 0.13).max(0.1);
            pruning.old_fork(m, bark, leader(joint), radius(joint));
            break;
        }
    }
    for i in 0..8 {
        let (x, z) = (i as f32 * 2.4 + rng.range(-0.35, 0.35)).sin_cos();
        let mut a = leader(0.037);
        let run = rng.range(0.84, 2.02);
        for j in 1..=9 {
            let t = j as f32 / 9.;
            let d = (-p.0 - EDGE - run * x * t).max(0.23);
            let b = foot(-1., d, p.2 + run * z * t + rng.range(-0.055, 0.055))
                + V::UP * (0.058 - 0.068 * t + rng.range(-0.021, 0.015));
            wood(
                m,
                bark,
                a,
                b,
                r * (1.1 - t) * 0.68,
                r * (1. - t) * 0.68,
                Grain::Along,
            );
            a = b;
        }
    }
    for i in 0..9 {
        let (x, z) = (i as f32 * 2.4 + rng.range(-0.4, 0.4)).sin_cos();
        let t = i as f32 / 9.;
        let dir = V(x, 0., z);
        let attachment = 0.17 + 0.61 * t + rng.range(-0.04, 0.04);
        let fork = leader(attachment);
        let crown = fork
            + V::UP * (h * rng.range(0.16, 0.35))
            + dir * (h * (0.48 - 0.31 * t) * rng.range(0.62, 1.08));
        let knot = fork.lerp(crown, 0.51)
            + V::UP * rng.range(-0.22, 0.2)
            + dir.cross(V::UP) * rng.range(-0.24, 0.24);
        let width = r * (0.54 - 0.35 * t);
        let intact = attachment <= top
            && pruning.limb(
                m,
                bark,
                [fork, knot],
                [width, width * 0.62],
                Grain::Fork {
                    parent_radius: radius(attachment),
                },
            )
            && pruning.limb(
                m,
                bark,
                [knot - (crown - knot).unit() * 0.024, crown],
                [width * 0.64, 0.009],
                Grain::Along,
            );
        // Still sample removed twigs so the surrounding trees, verge and
        // grass keep their original random sequence.
        for j in 0..6 {
            let a = knot.lerp(crown, rng.f());
            let angle = TAU * j as f32 / 6. + rng.range(-0.2, 0.2);
            let branch =
                V(angle.cos(), rng.range(-0.52, 0.98), angle.sin()) * rng.range(0.27, 0.67);
            let b = a + branch;
            let keep = intact && pruning.limb(m, bark, [a, b], [0.018, 0.004], Grain::Along);
            for base in [b, a.lerp(b, 0.59)] {
                let stem =
                    (branch.unit() + V::UP * rng.range(0.25, 1.35)).unit() * rng.range(0.46, 0.96);
                sprays.push(Spray {
                    base,
                    stem,
                    width: rng.range(0.47, 0.94) * f32::from(keep),
                    tile: BROADLEAF,
                    tint: V(0.87, 0.85, 0.95) * rng.range(0.64, 1.08),
                });
            }
        }
    }
}

fn undergrowth(sprays: &mut Vec<Spray>, s: f32) {
    let mut rng = Rng::new(if s < 0. { 3217 } else { 9231 });
    for k in -60i32..60 {
        let close = k.abs() < 17;
        for _ in 0..if close { 92 } else { 18 } {
            let z = k as f32 + rng.f();
            let d = 0.225 + rng.f().powi(2) * if close { 5.6 } else { 4.4 };
            let p = foot(s, d, z);
            if p.1 < 0.003 {
                continue;
            }
            let cut = hill(s, z);
            let patch = noise(0.85 * d, z * 0.75);
            // A few scoured patches expose the buttress roots.
            if cut > 0.5 && d < 1.42 && noise(2.1 * d, z * 1.2) + rng.f() * 0.55 < 0.16 {
                continue;
            }
            if d < 0.61 && patch < rng.range(-0.95, 0.29) + 0.34 * cut {
                continue;
            }
            let tile = if d < 1.1 && cut < 0.26 && rng.f() < 0.69 {
                0
            } else if rng.f() < 0.41 + 0.38 * cut {
                3
            } else {
                1
            };
            let a = rng.range(0., TAU);
            let size = rng.range(0.17, 0.52)
                * (0.95 + 0.41 * patch)
                * (0.44 + 0.78 * ease((d - 0.18) * 1.26))
                * (if close { 1. } else { 1.38 });
            let stem = V(0.23 * a.cos(), 1., 0.23 * a.sin()) * size;
            let tint = V(1.02, 0.90, 1.04) * rng.range(0.72, 1.13) * (1. - cut * 0.23);
            sprays.push(Spray {
                base: p - V::UP * (size * 0.115),
                stem,
                width: size * rng.range(0.86, 1.44),
                tile,
                tint,
            });
        }
        // Irregular low scrub beyond the grasses. Leave gaps between copses
        // through which the balconies remain visible.
        for _ in 0..6 {
            let z = k as f32 + rng.f();
            let d = rng.range(3.8, 10.4);
            let h = (0.98 + 0.78 * noise(z * 0.26, d * 0.32)) * rng.range(0.61, 1.32);
            sprays.push(Spray {
                base: foot(s, d, z) - V::UP * 0.12,
                stem: V(rng.range(-0.37, 0.37), h, 0.),
                width: h * 1.26,
                tile: BROADLEAF,
                tint: V(0.75, 0.85, 0.88) * rng.range(0.73, 1.07),
            });
        }
    }
}

// First two rows are the original roadside atlas shared with the light bake.
// The other two rows depict successively larger masses of much finer foliage.
const BROADLEAF: u8 = 2;
const TWIG: u8 = 4;
const BOUGH: u8 = 5;
const SHRUB: u8 = 6;
const CROWN: u8 = 7;

fn broadleaf_uv(variant: u8, x: f32, v: f32) -> (f32, f32) {
    (
        (f32::from(variant & 1) + 0.016 + 0.968 * x) * 0.25,
        (2. + f32::from(variant >> 1) + 0.984 - 0.968 * v) * 0.125,
    )
}

fn leaves(m: &mut Mesh, rng: &mut Rng, spray: Spray) {
    let Spray {
        base,
        stem,
        width,
        tile,
        tint,
    } = spray;
    let axis = stem.unit();
    let start = rng.range(0., TAU);
    // At this distance a nearly edge-on tree compresses whole branches
    // into vertical streaks. Splay the two faces about the street, fixed
    // in world space so the reflection and the walking view agree.
    let (right, start) = if tile >= TWIG {
        let across = axis.cross(V(base.0, 0., base.2)).unit();
        (across, std::f32::consts::FRAC_PI_4 + 0.14 * start.sin())
    } else {
        let up = if axis.1.abs() > 0.92 {
            V(0., 0., 1.)
        } else {
            V::UP
        };
        (axis.cross(up).unit(), start)
    };
    let front = axis.cross(right);
    let near = base.2.abs() < 16. && base.0.abs() < 9.;
    let anchor = wind_anchor(base);
    for i in 0..2 {
        let (a, b) = (start + i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let across = right * a + front * b;
        let face = axis.cross(across);
        let skin = Mat::Sprig.skin(tint * rng.range(0.93, 1.05));
        let curve = rng.range(-0.23, 0.23);
        // The roadside broadleaf tile holds four different sprays. Use
        // the next two bits of the mirror draw so the rest of the verge
        // keeps its exact layout, even for culled branches.
        let orientation = rng.f();
        let flip = orientation < 0.5;
        let variant = (orientation * 8.) as u8 & 3;
        if width == 0. {
            continue;
        }
        m.patch(if near { 2 } else { 1 }, 1, |u, v| {
            let bend = curve * (u - 0.5).abs() * v;
            let p = base + stem * v + (across * (u - 0.5) + face * bend) * width;
            let n = (axis + across * (u - 0.5) + V::UP * 0.38).unit();
            let x = if flip { 1. - u } else { u };
            let (s, t) = if tile == BROADLEAF {
                broadleaf_uv(variant, x, v)
            } else {
                (
                    ((tile % 2) as f32 + 0.008 + 0.984 * x) * 0.5,
                    ((tile / 2) as f32 + 0.992 - 0.984 * v) * 0.25,
                )
            };
            let mut vertex = skin.v(p, n, s, t, v * stem.len().min(1.));
            vertex.jaw_gill = anchor;
            vertex
        });
    }
}

// The shared greens are in world space beyond the road's curved shoulders.
// Keep the foot of the flats behind shrubs and break up the long roofline
// with a few broad, high crowns. These are seen only at a distance.
fn courtyard(m: &mut Mesh) -> Vec<Spray> {
    let mut rng = Rng::new(64416);
    let mut sprays = Vec::new();
    let bark = Mat::Bark.skin(V(0.31, 0.28, 0.23));
    for (x, z, h) in [
        (-18., -39., 5.4),
        (-9.6, -41., 7.6),
        (-4.9, -45., 5.7),
        (2.9, -43., 7.1),
        (6.1, -46., 4.5),
        (12., -48., 5.3),
        (26., -55., 4.5),
        (13., 40., 6.3),
        (23., 42., 7.6),
    ] {
        let foot = V(x, 0., z);
        let lean = V(rng.range(-0.84, 0.84), 0., rng.range(-0.6, 0.6));
        let mut root = foot;
        for i in 0..12 {
            let t = i as f32 / 12.;
            let joint = foot + V::UP * h * (0.29 + 0.55 * t) + lean * t;
            wood(
                m,
                bark,
                root,
                joint,
                h * (0.026 - 0.020 * t),
                h * (0.024 - 0.020 * t),
                Grain::Along,
            );
            root = joint;
            let (s, c) = (t * 28.8 + x).sin_cos();
            let radial = V(s, 0., c);
            let shoulder =
                joint + (radial * rng.range(0.07, 0.23) + V::UP * 0.17) * h * (1. - 0.54 * t);
            wood(m, bark, joint, shoulder, h * 0.012, h * 0.007, Grain::Along);
            for side in [-1., 1.] {
                let tip = shoulder
                    + (radial * rng.range(0.07, 0.29)
                        + V::UP * rng.range(0.08, 0.27)
                        + V(c, 0., -s) * side * 0.125)
                        * h
                        * (1. - 0.6 * t);
                wood(m, bark, shoulder, tip, h * 0.007, 0.019, Grain::Along);
                let exposure = 0.72 + t * 0.2 - s * 0.13;
                for _ in 0..7 {
                    let w = h * rng.range(0.12, 0.28);
                    sprays.push(Spray {
                        base: tip
                            + V(
                                rng.range(-0.52, 0.52),
                                rng.range(-0.58, 0.13),
                                rng.range(-0.52, 0.52),
                            ) * w,
                        stem: (radial * 0.39 + V::UP * 0.86) * w,
                        width: w * 1.28,
                        tile: if w * 1.28 < 1.18 { TWIG } else { BOUGH },
                        tint: V(0.82, 0.83, 1.03) * exposure * rng.range(0.67, 1.23),
                    });
                }
            }
        }
    }
    for (z, lo, hi) in [(-52., -46, 13), (-56., 14, 45), (43., 7, 48)] {
        for x in lo..hi {
            let w = 2.8 + noise(x as f32 * 0.12, z) * 1.45 + rng.range(-0.46, 0.46);
            sprays.push(Spray {
                base: V(x as f32, 0., z + rng.range(-1., 1.)),
                stem: V(0.24, w, 0.),
                width: w * 1.45,
                tile: SHRUB,
                tint: V(0.65, 0.75, 0.94) * rng.range(0.8, 1.14),
            });
        }
    }
    sprays
}

// Behind the open verges, overlap the crowns of three stands of trees.
// The continuous shaded understorey also closes gaps below the leaves
// when the eye moves to either edge of the pavement.
fn understorey(m: &mut Mesh) {
    const SEGMENTS: usize = 512;
    // Start below the existing shoulders and stay below the dry road
    // until past the bend. Negative heights would be treated as water.
    let shade = Mat::Understorey.skin(V(0.24, 0.34, 0.145));
    m.grid(SEGMENTS, 2, |i, j| {
        let a = TAU * (i % SEGMENTS) as f32 / SEGMENTS as f32;
        let (s, c) = a.sin_cos();
        let dir = V(s, 0., -c);
        let top = 4.2 + 0.95 * noise(19. * s, 19. * c) + 0.48 * noise(65. * s, 65. * c);
        let (radius, y) = [(17., 0.01), (68., 0.01), (147., top)][j];
        shade.v(dir * radius + V::UP * y, V::UP, 0., 0., 0.)
    });
}

// Break up the exposed edge of the soil where the view opens sideways.
fn scrub(m: &mut Mesh, canopy: &mut skylight::Canopy) {
    let mut rng = Rng::new(7315);
    for side in [-1., 1.] {
        for i in -42..42 {
            let z = i as f32 * 0.5 + rng.range(-0.23, 0.23);
            let d = rng.range(10.5, 15.8);
            let h = rng.range(0.65, 1.53) + 0.41 * noise(z * 0.35, side);
            let spray = Spray {
                base: foot(side, d, z) - V::UP * 0.09,
                stem: V(0.12, h, -0.06),
                width: h * 1.52,
                tile: BROADLEAF,
                tint: V(0.76, 0.84, 0.87) * rng.range(0.72, 1.03),
            };
            let first = m.vertices.len();
            leaves(m, &mut rng, spray);
            canopy.branch(&spray, first..m.vertices.len());
        }
    }
}

fn treeline(m: &mut Mesh, canopy: &mut skylight::Canopy) {
    let mut rng = Rng::new(11985);
    for (count, distance, scale) in [(156, 80., 0.725), (210, 116., 0.99), (270, 138., 1.23)] {
        for i in 0..count {
            let a = TAU * (i as f32 + rng.f() * 0.48) / count as f32;
            let (s, c) = a.sin_cos();
            let foot = V(s, 0., -c) * (distance + rng.range(-9., 9.));
            let h = scale
                * (6.2
                    + 1.9 * noise(s * 9. + 15., c * 9.)
                    + 1.55 * noise(s * 22., c * 22.)
                    + rng.range(-1.8, 1.8));
            let tint = V(0.71, 0.83, 0.91) * rng.range(0.74, 1.17);
            for j in 0..5 {
                let theta = a + j as f32 * 2.4;
                let r = if j == 0 { 0. } else { rng.range(0.15, 0.42) };
                let k = if j == 0 { 1. } else { rng.range(0.56, 0.86) };
                let base = foot + V(r * theta.sin(), 1. - r * 0.55 - k, r * theta.cos()) * h;
                canopy.add(
                    m,
                    &mut rng,
                    Spray {
                        base,
                        stem: V(0.05, 1., -0.03) * k * h,
                        width: h * k * 1.47,
                        tile: if h * k * 1.47 < 5.6 { SHRUB } else { CROWN },
                        tint: tint * (0.98 - 0.35 * r),
                    },
                );
            }
        }
    }
}

pub(super) fn woodland(m: &mut Mesh) -> usize {
    let start = m.vertices.len();
    let mut sprays = Vec::new();
    let mut rng = Rng::new(7523);
    let mut pruning = Pruner::new();
    for (d, z, h, lean) in [
        (1.42, -5.32, 4.68, 0.27),
        (2.11, -6.2, 5.36, -0.72),
        (0.93, -7.97, 4.02, 1.04),
        (3.04, -8.87, 4.59, -0.56),
        (1.16, -9.44, 4.1, 0.72),
        (3.62, -11.2, 3.82, 0.15),
        (4.75, -3.13, 4.33, -0.65),
    ] {
        tree(
            m,
            &mut rng,
            &mut sprays,
            &mut pruning,
            foot(-1., d, z),
            h,
            V(lean, 0., 0.28),
        );
    }
    // Build solid leaves before the cutout pass. Keep the spent sprays in
    // sequence so the random rotations of the rest of the verge don't move.
    let mut shoots = Rng::new(0x54ce_3301);
    let mut thicket = skylight::Canopy::default();
    for spray in &mut sprays {
        if spray.width > 0. {
            pruning.fit(spray);
            if spray.width > 0. && crown::near_path(spray) {
                // An overhanging shoot can shade the shrubs below.
                thicket.branch(spray, 0..0);
                crown::shoot(m, &mut shoots, spray);
                spray.width = 0.;
            }
        }
    }
    washout::plants(m);
    // Resume the original gravel and foliage sequence independently of leaf counts.
    let mut rng = Rng::new(0xa2b4_fe46_8dc9_c527);
    let concrete: Vec<[V; 3]> = m
        .indices
        .chunks_exact(3)
        .filter_map(|ids| {
            let a = m.vertices[ids[0] as usize];
            if a.material != Mat::Curb.raw() || a.p.0 < 0. || (a.p.2 + 5.5).abs() > 2. {
                return None;
            }
            Some([
                a.p,
                m.vertices[ids[1] as usize].p,
                m.vertices[ids[2] as usize].p,
            ])
        })
        .collect();
    let mut gravel = Rng::new(8157);
    let mut placed: Vec<(V, f32)> = Vec::new();
    for _ in 0..840 {
        let d = rng.range(-0.46, 0.62);
        let z = rng.range(-7.42, -3.56);
        let p = if d < 0. {
            super::road(EDGE + d, z)
        } else {
            foot(1., d, z)
        };
        let r = rng.range(0.003, 0.023);
        let skin = Mat::Stone.skin(V(0.48, 0.41, 0.35) * rng.range(0.61, 1.29));
        if (d.abs() < 0.32 && concrete.iter().any(|&tri| kerb::overlaps(tri, p, r * 1.60)))
            || placed
                .iter()
                .any(|&(q, size)| (p - q).len() < 1.20 * (r + size))
        {
            continue;
        }
        placed.push((p, r));
        super::aggregate::build(
            m,
            p - V::UP * (0.08 * r),
            r,
            skin,
            gravel.range(-0.25, 0.25),
            gravel.range(0., TAU),
        );
    }
    let patch_start = sprays.len();
    undergrowth(&mut sprays, -1.);
    undergrowth(&mut sprays, 1.);
    let mut blades = Rng::new(9481);
    for spray in &mut sprays[patch_start..] {
        herbs::grow(m, spray, &mut blades);
    }
    route::follow(m, start);
    // Place whole saplings in the frame of the road at their roots.
    let mut branches = Rng::new(0x311f_4c79);
    let mut fans = Vec::new();
    let wood_start = m.vertices.len();
    for spray in &mut sprays[patch_start..] {
        if spray.tile == BROADLEAF && spray.base.2.abs() < 42. {
            sapling::grow(m, &mut fans, &mut branches, spray);
            // Keep the former random draws in leaves, as for the tall trees.
            spray.width = 0.;
        }
    }
    let wood = wood_start..m.vertices.len();
    let distant = courtyard(m);
    understorey(m);
    let foliage_start = m.indices.len();
    let leaves_start = m.vertices.len();
    for spray in sprays {
        let first = m.vertices.len();
        leaves(m, &mut rng, spray);
        if spray.tile == BROADLEAF {
            thicket.branch(&spray, first..m.vertices.len());
        }
    }
    scrub(m, &mut thicket);
    route::follow(m, leaves_start);
    for fan in fans {
        fan.draw(m, &mut thicket);
    }
    thicket.bake_verge(m, wood);
    let mut canopy = skylight::Canopy::default();
    for spray in distant {
        canopy.add(m, &mut rng, spray);
    }
    treeline(m, &mut canopy);
    canopy.bake(m);
    foliage_start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bark_keeps_the_same_fibres_through_a_bend_and_a_finite_axis_at_the_tip() {
        let mut m = Mesh::default();
        let bark = Mat::Bark.skin(WHITE);
        let a = V::default();
        let b = V(0.17, 0.48, 0.12);
        let tip = V(0.12, 1., 0.2);
        let grain = Grain::Leader(tip - a);
        wood(&mut m, bark, a, b, 0.13, 0.09, grain);
        wood(&mut m, bark, b, tip, 0.09, 0., grain);
        for v in &m.vertices {
            let axis = V(v.uv[0], v.uv[1], v.motion);
            assert!(axis.len() > 0.0001);
            assert!(axis.unit().dot(tip.unit()) > 0.9999);
        }
    }

    #[test]
    fn ground_beyond_the_verge_closes_the_horizon_above_water() {
        let mut m = Mesh::default();
        understorey(&mut m);
        assert!(m.vertices.iter().all(|v| v.p.1 > 0.));
        // At eye level the outer ring must have no gap, including the seam.
        let rim: Vec<_> = m
            .vertices
            .iter()
            .filter(|v| v.p.1 > 1.6)
            .map(|v| v.p)
            .collect();
        assert!(!rim.is_empty());
        assert_eq!(rim.first(), rim.last());
        assert!(rim.windows(2).all(|w| (w[0] - w[1]).len() < 3.));
    }
    #[test]
    fn water_continues_past_the_broken_kerb_and_stops_on_the_bank() {
        for j in 0..=NZ {
            let z = j as f32 * STEP - 11.;
            if (-7.5..=-3.5).contains(&z) {
                assert!((soil(1., 0., z) - height(EDGE, z)).abs() < 1e-5);
                assert!(!super::super::flooded(EDGE + 1.35, z));
            }
        }
        for i in 0..=12 {
            assert!(super::super::flooded(EDGE - 0.45 + 0.05 * i as f32, -5.28));
        }
        assert!(!super::super::flooded(EDGE + 0.1, -2.));
        assert!(!super::super::flooded(-EDGE - 0.1, -5.28));
    }

    #[test]
    fn stems_and_blades_sample_the_same_wind_at_each_joint() {
        let mut m = Mesh::default();
        washout::plants(&mut m);
        let bank_end = m.vertices.len();
        let base = V(-4.8, 2.5, -5.);
        crown::shoot(
            &mut m,
            &mut Rng::new(25),
            &Spray {
                base,
                stem: V(0.5, 0.3, 0.1),
                width: 0.6,
                tile: BROADLEAF,
                tint: WHITE,
            },
        );
        let (bank, shoot) = m.vertices.split_at(bank_end);
        assert!(bank.iter().any(|v| v.motion > 0.2));
        for v in bank {
            let [x, z] = v.jaw_gill;
            let root = soil(1., x - EDGE, z) - 0.038;
            assert!((v.p.1 - v.motion - root).abs() < 1e-5);
        }
        for kind in [Mat::CrownLeaf.raw(), Mat::Twig.raw()] {
            assert!(shoot.iter().any(|v| v.material == kind));
        }
        for v in shoot {
            assert_eq!(v.jaw_gill, [base.0, base.2]);
            assert_eq!(v.motion, (v.p - base).len().min(1.));
        }
    }

    #[test]
    fn broadleaf_triangles_stay_in_one_of_four_baked_sprays() {
        let mut m = Mesh::default();
        let mut rng = Rng::new(37);
        for _ in 0..32 {
            leaves(
                &mut m,
                &mut rng,
                Spray {
                    base: V(8., 0., 1.),
                    stem: V::UP,
                    width: 1.,
                    tile: BROADLEAF,
                    tint: WHITE,
                },
            );
        }
        let mut seen = [false; 4];
        for triangle in m.indices.chunks_exact(3) {
            let cells = [triangle[0], triangle[1], triangle[2]].map(|i| {
                let [u, v] = m.vertices[i as usize].uv;
                let x = u * 4.;
                let y = v * 8. - 2.;
                for value in [x, y] {
                    assert!((0.0..2.0).contains(&value));
                    assert!((0.015..0.985).contains(&value.fract()));
                }
                y as usize * 2 + x as usize
            });
            assert_eq!(cells, [cells[0]; 3]);
            seen[cells[0]] = true;
        }
        assert!(seen.into_iter().all(|used| used));
    }

    #[test]
    fn distant_foliage_stays_outside_the_baked_page_and_faces_the_road() {
        let mut m = Mesh::default();
        let mut rng = Rng::new(37);
        let sprays = courtyard(&mut m);
        let first = m.indices.len();
        let mut canopy = skylight::Canopy::default();
        for spray in sprays {
            canopy.add(&mut m, &mut rng, spray);
        }
        treeline(&mut m, &mut canopy);
        canopy.bake(&mut m);
        let mut seen = [false; 4];
        for tri in m.indices[first..].chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|id| m.vertices[id as usize]);
            let tile = |uv: [f32; 2]| (uv[1] * 4.) as u8 * 2 + (uv[0] * 2.) as u8;
            assert!(a.jaw_gill.iter().all(|l| (0.0..=1.0).contains(l)));
            let id = tile(a.uv);
            assert!((TWIG..=CROWN).contains(&id));
            assert_eq!(id, tile(b.uv));
            assert_eq!(id, tile(c.uv));
            seen[(id - TWIG) as usize] = true;
            let normal = (b.p - a.p).cross(c.p - a.p).unit();
            let toward = V(a.p.0, 0., a.p.2).unit();
            assert!(normal.dot(toward).abs() > 0.4);
        }
        assert!(seen.into_iter().all(|used| used));
    }

    #[test]
    fn only_cutouts_use_the_foliage_pass() {
        let mut m = Mesh::default();
        let first = woodland(&mut m);
        assert!(first > 0 && first < m.indices.len());
        for (i, &index) in m.indices.iter().enumerate() {
            let v = &m.vertices[index as usize];
            assert_eq!(i >= first, v.material == Mat::Sprig.raw());
            assert!(v.p.len().is_finite() && v.n.len() > 0.95);
            if i >= first {
                assert!(v.uv.iter().all(|u| (0.0..1.0).contains(u)));
            }
        }
    }
}
