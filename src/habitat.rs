mod bounce;
pub use bounce::BounceLight;
pub mod canopy;
mod floor;
pub use floor::Floor;
mod gravel;
mod plants;
pub use plants::bubble_sites;
mod rock;
pub(crate) use rock::Relief;
mod sediment;
mod wood;
use plants::{Blade, Leaf, Node, Planting, Stem, rosette, stem_patch};

use crate::{
    math::{Rng, V},
    mesh::{Mesh, Skin},
};
use std::f32::consts::{PI, TAU};

// Keep the two world-space tips at their original f32 positions. Angelfish
// visit them and even rounding a waypoint can change a feeding replay.
const LEFT_TIP: V = V(-0.8499999, 1.9236296, -0.4);
const RIGHT_TIP: V = V(2.2000003, 0.93394643, 0.099999964);
const LEFT_PLANTS: (f32, f32, f32, f32, Stem) = (-2.2, 0.75, 0.42, 0.67, Stem::Bacopa);
const RIGHT_PLANTS: (f32, f32, f32, f32, Stem) = (3.52, 1.31, 0.54, 0.88, Stem::SuperRed);

const GRAVEL_COUNT: usize = 3400;
const GRAVEL_MATERIAL: u8 = 10;

// Each seed records the old generator state at the start of that feature
// (7e76150). Keep it with the feature when moving or reordering the layout.
// New features can use any fresh seed. Never advance another feature's RNG.
const GRAVEL_SEED: u64 = 0x5c19_a547_fd7d_d1a1;
const BACKGROUND_SEED: u64 = 0xcf81_ed79_69a4_d5c5;
const CARPET_SEED: u64 = 0x0307_d4f8_ebab_d4fd;

// Root, spread of the outer leaves, and seed of each shelter crown.
const SHELTERS: [(V, V, u64); 3] = [
    (
        V(1.95, 0., 0.86),
        V(-0.98, 0.48, 0.38),
        0x1a81_a5a7_1f12_9d19,
    ),
    (
        V(-0.74, 0., 1.54),
        V(0.78, 0.51, 0.20),
        0x1daf_ab4e_9cdb_f07e,
    ),
    (
        V(0.87, 0., -2.97),
        V(-0.32, 0.51, 0.87),
        0x4d8a_f6b6_9dd4_8387,
    ),
];

pub fn shrimp_roots() -> impl Iterator<Item = V> {
    SHELTERS.iter().map(|&(root, _, _)| root)
}

pub fn angelfish_landmarks() -> [V; 4] {
    let foliage = |(x, z, _, height, _)| on_bed(x, z) + V::UP * height;
    [
        LEFT_TIP,
        RIGHT_TIP,
        foliage(LEFT_PLANTS),
        foliage(RIGHT_PLANTS),
    ]
}

fn channel(z: f32) -> f32 {
    0.7 + (z * 0.56).sin() * 1.35
}

pub fn bed(x: f32, z: f32) -> f32 {
    let path = channel(z);
    let bank = 1. - (-((x - path) / 2.65).powi(2)).exp();
    -0.40 - 0.058 * z
        + bank * (0.36 + 0.19 * (x * 0.86 + z * 0.68).sin())
        + 0.045 * (x * 2.2 + z).sin() * (z * 1.6).cos()
}
const SAND_COLS: usize = 112;
const SAND_ROWS: usize = 72;
// Interpolate the exact triangle supporting a foot, including on the ridges.
pub fn sand_height(x: f32, z: f32) -> f32 {
    let dx = 22. / SAND_COLS as f32;
    let dz = 15. / SAND_ROWS as f32;
    let gx = (x + 11.) / dx;
    let gz = (z + 9.) / dz;
    let x0 = gx.floor() * dx - 11.;
    let z0 = gz.floor() * dz - 9.;
    let (u, v) = (gx.fract(), gz.fract());
    let right = bed(x0 + dx, z0);
    let far = bed(x0, z0 + dz);
    if u + v <= 1. {
        bed(x0, z0) * (1. - u - v) + right * u + far * v
    } else {
        bed(x0 + dx, z0 + dz) * (u + v - 1.) + right * (1. - v) + far * (1. - u)
    }
}
fn on_bed(x: f32, z: f32) -> V {
    V(x, bed(x, z), z)
}

// Sample a triangle in horizontal projection, including its boundary.
fn sample_xz([a, b, c]: [V; 3], spacing: f32, mut visit: impl FnMut(V)) {
    let steps = |v: V| ((v.0.abs().max(v.2.abs()) / spacing).ceil() as usize).max(1);
    let rows = steps(b - a).max(steps(c - a));
    for i in 0..=rows {
        let t = i as f32 / rows as f32;
        let left = a.lerp(b, t);
        let right = a.lerp(c, t);
        let cols = steps(right - left);
        for j in 0..=cols {
            let p = left.lerp(right, j as f32 / cols as f32);
            visit(p);
        }
    }
}

fn stone(mesh: &mut Mesh, c: V, r: V, seed: f32, skin: Skin, detail: usize) {
    let point = |u: f32, v: f32| {
        let (s, k) = (u * TAU).sin_cos();
        let (y, h) = ((v - 0.5) * PI).sin_cos();
        let d = V(h * k, y, h * s);
        let wob = 1.
            + 0.11 * (5. * d.0 + 3. * d.1 + seed).sin() * (5. * d.2 - seed).sin()
            + 0.065 * (11. * d.1 + 4. * d.2 + seed * 1.3).sin()
            + 0.032 * (17. * d.0 - 8. * d.2).cos();
        let sq = |a: f32| a.signum() * a.abs().powf(0.79);
        c + V(
            (sq(d.0) + 0.19 * y) * r.0,
            sq(y) * r.1,
            (sq(d.2) - 0.13 * y) * r.2,
        ) * wob
    };
    mesh.patch(detail, detail / 2, |u, v| {
        let n = (point(u, v + 0.0005) - point(u, v - 0.0005))
            .cross(point(u + 0.0005, v) - point(u - 0.0005, v))
            .unit();
        // A longitude collapses at each pole. All copies there must
        // agree on the slope used by the weathering pass.
        let n = if v == 1. {
            V::UP
        } else if v == 0. {
            -V::UP
        } else {
            n
        };
        skin.v(point(u, v), n, 0., 0., 0.)
    });
}

pub fn build(mesh: &mut Mesh) -> Relief {
    build_with_gravel(mesh, GRAVEL_COUNT)
}

fn build_with_gravel(mesh: &mut Mesh, count: usize) -> Relief {
    sand(mesh);
    let first_solid = mesh.indices.len();
    mesh.sand_end = first_solid;
    let relief = rocks(mesh);
    let rock_faces = first_solid..mesh.indices.len();
    let wood = driftwood(mesh);
    let first_detail = mesh.indices.len();
    gravel::scatter(mesh, first_solid, count);
    let first_root = mesh.indices.len();
    wood::fallen_root(mesh);
    let root_faces = first_root..mesh.indices.len();
    // Include the raised sand and its chips in the same probe as the root.
    sediment::settle(mesh, rock_faces, root_faces, &relief);
    mesh.floor_detail = first_detail..mesh.indices.len();
    let mut planting = Planting {
        rocks: Some(&relief),
        wood,
    };
    background_plants(mesh, &planting);
    outcrop_plants(mesh, &planting);
    carpet(mesh, &planting);
    stems(mesh, &planting);
    // Keep the three shelter crowns at their established sites.
    planting.rocks = None;
    shelters(mesh, &planting);
    plants::colour_repens(mesh);
    relief
}

// Continue the same grid past the habitat. Keep every interior sample in
// place for sand_height, then gradually widen the cells in the distance.
const SAND_MARGIN: usize = 16;
fn sand_axis(i: usize, cells: usize) -> (f32, f32) {
    let edge = i.clamp(SAND_MARGIN, SAND_MARGIN + cells);
    let t = (i as f32 - edge as f32) / SAND_MARGIN as f32;
    (
        (edge - SAND_MARGIN) as f32 / cells as f32,
        t * (0.4 + 0.6 * t.abs()),
    )
}

fn sand(mesh: &mut Mesh) {
    const WIDTH: f32 = 8.;
    let sand = Skin::new(0, V(1., 1., 1.));
    mesh.grid(
        SAND_COLS + 2 * SAND_MARGIN,
        SAND_ROWS + 2 * SAND_MARGIN,
        |i, j| {
            let (u, dx) = sand_axis(i, SAND_COLS);
            let (v, dz) = sand_axis(j, SAND_ROWS);
            let x = (u - 0.5) * 22. + WIDTH * dx;
            let z = v * 15. - 9. + WIDTH * dz;
            // Ease out the ridges before the coarse cells can silhouette
            // against the water at grazing angles.
            let height = |ox: f32, oz: f32| {
                let (x, z) = (x + ox, z + oz);
                if dx == 0. && dz == 0. {
                    return bed(x, z);
                }
                let r2 = (dx + ox / WIDTH).powi(2) + (dz + oz / WIDTH).powi(2);
                let relief = (1. - 6. * r2).max(0.).powi(2);
                bed(x, z) * relief + (-0.12 - 0.04 * z) * (1. - relief)
            };
            sand.v(
                V(x, height(0., 0.), z),
                V(
                    height(-0.01, 0.) - height(0.01, 0.),
                    0.02,
                    height(0., -0.01) - height(0., 0.01),
                )
                .unit(),
                // Sand grain uses world space. UV measures the fraction of
                // the margin traversed on each axis, zero inside the tank.
                dx,
                dz,
                0.,
            )
        },
    );
}

// Each outcrop has its own rock and plant seeds, sharing only its site and size.
struct Outcrop {
    site: (f32, f32, f32),
    rocks: u64,
    plants: u64,
}
const OUTCROPS: &[Outcrop] = &[
    Outcrop {
        site: (-3.55, 0.2, 1.25),
        rocks: 0x0000_0000_ada6_2026,
        plants: 0x8166_5a6a_f929_90e9,
    },
    Outcrop {
        site: (-2.25, -0.4, 0.87),
        rocks: 0xd782_32eb_c035_dfe7,
        plants: 0x207b_3ab0_df7f_1075,
    },
    Outcrop {
        site: (-4.8, -1.7, 1.38),
        rocks: 0xb45c_0982_88b4_f25c,
        plants: 0x781b_d8ec_f2f7_5641,
    },
    Outcrop {
        site: (3.48, -0.72, 1.04),
        rocks: 0x3b9c_35e0_45b3_ca15,
        plants: 0x23ef_c1ff_320c_ce4d,
    },
    Outcrop {
        site: (4.65, 0.70, 1.16),
        rocks: 0x6d9f_849d_6844_d6e2,
        plants: 0x03a9_c5c1_186a_2499,
    },
    Outcrop {
        site: (2.48, -1.68, 0.68),
        rocks: 0x13e3_184e_fbb5_56d3,
        plants: 0x9705_7b5f_0f36_4525,
    },
    Outcrop {
        site: (-0.9, -3.94, 0.64),
        rocks: 0x0fa6_eff0_e2a8_1b38,
        plants: 0x4f73_7057_87a0_5bf1,
    },
];

fn rocks(mesh: &mut Mesh) -> rock::Relief {
    let start = mesh.vertices.len();
    let first_index = mesh.indices.len();
    for group in OUTCROPS {
        let (x, z, s) = group.site;
        let mut rng = Rng::new(group.rocks);
        for i in 0..13 {
            let a = rng.f() * TAU;
            let d = if i == 0 {
                0.
            } else {
                rng.range(0.34, 1.36) * s
            };
            let p = on_bed(x + a.cos() * d, z + a.sin() * d);
            let r = s * if i == 0 { 1. } else { rng.range(0.18, 0.59) };
            let size = V(
                r * rng.range(0.7, 1.3),
                r * rng.range(0.68, 1.32),
                r * rng.range(0.64, 1.),
            );
            stone(
                mesh,
                p + V::UP * r * 0.14,
                size,
                rng.f() * 90.,
                Skin::new(1, V(rng.range(0.74, 1.15), rng.range(0.89, 1.04), 1.)),
                24,
            );
        }
    }
    rock::weather(mesh, start, first_index)
}

// Bury the open base of each sweep, including the downhill edge of an
// inclined trunk.
fn trunk_base(x: f32, z: f32, radius: f32) -> V {
    on_bed(x, z) - V::UP * (radius + 0.02)
}

// Tall trunks start behind the outcrops. The two low limbs come up on
// the near side, keeping their forks clear of the rock faces.
fn driftwood(mesh: &mut Mesh) -> wood::Branches {
    let mut branches = wood::Branches::default();
    let toward = |x, z, tip: V, r| (x, z, tip - trunk_base(x, z, r), r);
    for ((x, z, d, r), seed) in [
        (toward(-2.75, -2.84, LEFT_TIP, 0.30), 0xa104_b64f_b9e6_c59c),
        (
            (-2.94, -3.68, V(0.87, 3.54, 2.57), 0.27),
            0x0b06_541a_1b7d_c9b2,
        ),
        (
            (-2.64, 1.28, V(2.18, 0.88, -0.62), 0.18),
            0x33cd_1ee2_fd0f_06e1,
        ),
        (
            (4.14, -2.35, V(-2.99, 2.16, 0.50), 0.26),
            0xdbbf_7f37_da8f_ae84,
        ),
        (toward(3.02, 0.49, RIGHT_TIP, 0.17), 0x8980_ff74_1a66_411e),
        (
            (-5.17, -3.68, V(2.55, 3.07, 0.43), 0.22),
            0xd5e0_6bd2_ad80_a826,
        ),
    ] {
        branches.trunk(mesh, &mut Rng::new(seed), trunk_base(x, z, r), d, r);
    }
    branches
}

// Keep the channel visible above the sand. Tall blades return gradually
// on the banks, with the opening bending away behind the two rock groups.
fn background_scale(x: f32, z: f32) -> f32 {
    let lateral = (x - 0.72 * channel(z)).abs();
    let t = ((lateral - 1.05) / 2.5).clamp(0., 1.);
    // Link adjacent crowns into two unequal banks, with a dip between
    // peaks. Bend the ridge with depth so the side views have layers too.
    let ridge = x + 0.25 * (1.2 * z).sin();
    let crest = |center: f32, width: f32| (-((ridge - center) / width).powi(2)).exp();
    let bank = 0.61
        + 0.48 * crest(-4.65, 1.26)
        + 0.26 * crest(-7.55, 0.95)
        + 0.30 * crest(3.68, 1.12)
        + 0.40 * crest(6.74, 1.13);
    0.19 + (bank - 0.19) * t * t * (3. - 2. * t)
}

// The side panes reveal the strip beyond the planted banks. This separate
// detail range keeps the normal view, navigation and replay seeds unchanged.
pub fn outer_banks(mesh: &mut Mesh) {
    let mut rng = Rng::new(0xcd62_893b_31ab_8e00);
    let site = Planting::default();
    for side in [-1., 1.] {
        let first = mesh.vertices.len();
        for i in 0..52 {
            let z = rng.range(-7.3, 3.7);
            let x = side * rng.range(7.82, 10.35);
            let (leaf, size) = if i < 20 {
                (Leaf::Ribbon, rng.range(2.6, 4.55))
            } else if i < 34 {
                (Leaf::Sword, rng.range(0.73, 1.65))
            } else {
                (Leaf::Tenellus, rng.range(0.26, 0.58))
            };
            let z = if i < 20 { z.min(0.) - rng.f() * 0.8 } else { z };
            let root = V(x, sand_height(x, z) - 0.028, z);
            rosette(mesh, &site, &mut rng, root, size, leaf, 6);
        }
        for i in 0..180 {
            let x = side * rng.range(7.68, 10.86);
            let z = rng.range(-5.6, 5.79);
            let r = if i < 11 {
                rng.range(0.28, 0.79)
            } else {
                rng.range(0.024, 0.113)
            };
            let center = V(x, sand_height(x, z), z);
            let seed = rng.f() * 63.;
            let skin = Skin::new(
                if i < 11 { 1 } else { 10 },
                V(rng.range(0.7, 1.1), 0.95, 1.),
            );
            stone(
                mesh,
                center,
                V(r, 0.76 * r, 0.85 * r),
                seed,
                skin,
                if i < 11 { 12 } else { 5 },
            );
        }
        for v in &mut mesh.vertices[first..] {
            // Ease the long leaves back from the glass, including their sway.
            let limit = |x: f32, edge: f32| edge - 0.7 / (1. + (x - edge + 0.7) / 0.7);
            if v.p.0.abs() > 10.08 {
                v.p.0 = side * limit(v.p.0.abs(), 10.78);
            }
            if v.p.2 < -8.1 {
                v.p.2 = -limit(-v.p.2, 8.8);
            }
            if v.p.1 > 4.28 {
                v.p.1 = limit(v.p.1, 4.98);
            }
        }
    }
}

fn background_plants(mesh: &mut Mesh, planting: &Planting) {
    let mut rng = Rng::new(BACKGROUND_SEED);
    for _ in 0..245 {
        let (x, z) = (rng.range(-8., 8.), rng.range(-7.3, 1.5));
        if z > -3.4 && (x - channel(z)).abs() < 2.0 {
            continue;
        }
        let h = if z < -3.0 {
            rng.range(2.52, 4.38) * background_scale(x, z)
        } else {
            rng.range(0.6, 1.7)
        };
        rosette(mesh, planting, &mut rng, on_bed(x, z), h, Leaf::Ribbon, 8);
    }
}

fn outcrop_plants(mesh: &mut Mesh, planting: &Planting) {
    for group in OUTCROPS {
        let (x, z, s) = group.site;
        let mut rng = Rng::new(group.plants);
        for _ in 0..14 {
            let a = rng.f() * TAU;
            let d = s * rng.range(0.62, 1.47);
            let root = on_bed(x + d * a.cos(), z + d * a.sin());
            let h = rng.range(0.49, 1.02);
            rosette(mesh, planting, &mut rng, root, h, Leaf::Sword, 7);
        }
    }
}

fn carpet(mesh: &mut Mesh, planting: &Planting) {
    let mut rng = Rng::new(CARPET_SEED);
    for _ in 0..750 {
        let (x, z) = (rng.range(-7.8, 7.8), rng.range(-4.0, 4.2));
        let edge = (x - channel(z)).abs();
        if edge < 1.45 || (3.8 * x + 1.8 * z).sin() + 0.8 * (2.3 * z - x).cos() < -0.35 {
            continue;
        }
        // Shorter tufts grade into the open sand. Neighbours in the same
        // patch share a little of their height without changing placement.
        let pocket = 0.5 + 0.25 * (3.8 * x + 1.8 * z).sin() + 0.25 * (2.3 * z - x).cos();
        let bank = ((edge - 1.45) / 0.85).clamp(0., 1.);
        let h = rng.range(0.12, 0.42) * (0.56 + 0.38 * pocket + 0.23 * bank);
        rosette(mesh, planting, &mut rng, on_bed(x, z), h, Leaf::Tenellus, 5);
    }
}

fn stems(mesh: &mut Mesh, planting: &Planting) {
    for ((x, z, r, h, variety), seed) in [
        (
            (-3.4, -0.80, 0.84, 1.95, Stem::Repens),
            0x1c5a_e9a7_4fab_69cd,
        ),
        (
            (-2.36, -1.04, 0.81, 1.46, Stem::Bacopa),
            0x3f87_9e73_6250_92b3,
        ),
        (
            (3.05, -1.46, 0.89, 1.94, Stem::Repens),
            0x0951_a57f_85a3_fc33,
        ),
        (
            (4.07, -0.21, 0.67, 1.30, Stem::Bacopa),
            0xff02_99df_8e38_d43c,
        ),
        (
            (-1.83, -3.7, 0.90, 0.98, Stem::Bacopa),
            0x4b39_33a7_e21f_2043,
        ),
        (
            (1.23, -4.8, 1.08, 1.28, Stem::Bacopa),
            0x1773_fec9_3da5_e9dc,
        ),
        ((-5.9, -2.3, 0.8, 2.12, Stem::Bacopa), 0xe3bb_359c_5e11_cdfa),
        ((5.8, -2.7, 0.80, 2.40, Stem::Bacopa), 0x79b7_87b4_db79_3b53),
        (LEFT_PLANTS, 0x490e_4a15_d473_2bac),
        (RIGHT_PLANTS, 0x34a6_13d3_5622_7b2e),
    ] {
        stem_patch(
            mesh,
            planting,
            &mut Rng::new(seed),
            V(x, 0., z),
            r,
            h,
            variety,
        );
    }
}

fn shelters(mesh: &mut Mesh, planting: &Planting) {
    // Mature outer leaves arch over the channel. Their high tips provide shade
    // above bare sand, while the crown remains dense.
    for (site, spread, seed) in SHELTERS {
        let root = on_bed(site.0, site.2);
        rosette(
            mesh,
            planting,
            &mut Rng::new(seed),
            root,
            0.59,
            Leaf::Sword,
            9,
        );
        let side = V(-spread.2, 0., spread.0).unit();
        let outward = V(spread.0, 0., spread.2);
        // Two overlapping blades for shade and an older, drooping side
        // blade to break the sightline across the channel.
        for (offset, length, height, width, arch, age) in [
            (-0.38, 1.39, 1.07, 0.235, 0.30, 0.72),
            (-0.06, 1.26, 1.12, 0.205, 0.37, 0.80),
            (0.62, 0.60, 0.96, 0.185, 0.26, 0.94),
        ] {
            Blade {
                kind: Leaf::Sword,
                reach: outward * length + side * offset + V::UP * (height * spread.1),
                width,
                arch,
                twist: offset * 1.6,
                age,
                seed: (site.0 * 1.37 + offset).rem_euclid(1.),
            }
            .grow(mesh, Node::root(root), planting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Vertex;

    #[test]
    fn driftwood_clears_both_rock_banks() {
        let mut mesh = Mesh::default();
        let relief = rocks(&mut mesh);
        let first = mesh.indices.len();
        driftwood(&mut mesh);
        wood::fallen_root(&mut mesh);

        // Probe between the vertices too. A narrow spur can cross a
        // rock face even when the centre line of its parent is clear.
        for tri in mesh.indices[first..].chunks_exact(3) {
            let face = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].p);
            sample_xz(face, 0.025, |p| {
                assert_eq!(relief.cover(p), 0., "wood intersects rock at {p:?}");
            });
        }
    }

    #[test]
    fn planted_banks_keep_room_for_leaf_motion_beside_driftwood() {
        let mut mesh = Mesh::default();
        build(&mut mesh);
        let branches = driftwood(&mut Mesh::default());
        let mut close_leaves = [0; 2];
        for v in &mesh.vertices {
            if !matches!(v.material as u8, 3 | 4 | 11 | 12) {
                continue;
            }
            assert!(
                !branches.touches(v.p, 0.09 * v.motion),
                "plant crosses driftwood at {:?}",
                v.p
            );
            // Foliage should still reach the wood on both banks.
            if v.material != 11. && branches.touches(v.p, 0.12) {
                close_leaves[usize::from(v.p.0 > 0.)] += 1;
            }
        }
        assert!(close_leaves.iter().all(|&n| n > 100));
    }

    #[test]
    fn the_school_has_open_water_between_two_planted_banks() {
        let mut mesh = Mesh::default();
        build(&mut mesh);
        // Project resting leaves and branches onto the front view. Count
        // occupied cells, not vertices, so tessellation has little influence.
        let mut occupied = [[false; 90]; 20];
        let highest = mesh
            .vertices
            .iter()
            .filter(|v| v.material == 3.)
            .map(|v| v.p.1)
            .fold(0., f32::max);
        assert!(highest < 5.14, "ribbon above water at {highest}");
        for v in &mesh.vertices {
            if !matches!(v.material as u8, 2..=4 | 11 | 12) {
                continue;
            }
            let scale = crate::TANK_OVERVIEW / (crate::TANK_OVERVIEW - v.p.2);
            let x = v.p.0 * scale;
            let y = crate::OVERVIEW_HEIGHT + (v.p.1 - crate::OVERVIEW_HEIGHT) * scale;
            if (-4.5..4.5).contains(&x) && (1.6..3.6).contains(&y) {
                occupied[((y - 1.6) * 10.) as usize][((x + 4.5) * 10.) as usize] = true;
            }
        }
        let count = |start: usize| {
            occupied
                .iter()
                .map(|row| row[start..start + 20].iter().filter(|&&b| b).count())
                .sum::<usize>()
        };
        assert!(count(5) > 200 && count(65) > 200);
        assert!(count(35) < 100);
    }

    #[test]
    fn same_layout_reproduces_the_whole_mesh() {
        let mut a = Mesh::default();
        let mut b = Mesh::default();
        build(&mut a);
        build(&mut b);
        assert!(a.vertices == b.vertices);
        assert!(a.indices == b.indices);
    }

    #[test]
    fn another_pebble_leaves_every_other_triangle_unchanged() {
        let mut original = Mesh::default();
        let mut extra = Mesh::default();
        build(&mut original);
        build_with_gravel(&mut extra, GRAVEL_COUNT + 1);

        // The extra pebble shifts all later indices. Compare the referenced
        // vertices in drawing order, including normals, tints and leaf motion.
        fn non_gravel_corners(mesh: &Mesh) -> impl Iterator<Item = &Vertex> {
            mesh.indices
                .iter()
                .map(|&i| &mesh.vertices[i as usize])
                .filter(|v| v.material != GRAVEL_MATERIAL as f32)
        }
        assert!(extra.indices.len() > original.indices.len());
        assert!(non_gravel_corners(&original).eq(non_gravel_corners(&extra)));
    }

    #[test]
    fn sand_margin_preserves_the_contact_grid_and_fades_on_all_sides() {
        let mut mesh = Mesh::default();
        sand(&mut mesh);
        let cols = SAND_COLS + 2 * SAND_MARGIN;
        let rows = SAND_ROWS + 2 * SAND_MARGIN;
        for j in 0..=rows {
            for i in 0..=cols {
                let v = &mesh.vertices[j * (cols + 1) + i];
                if i == 0 || i == cols || j == 0 || j == rows {
                    assert!(v.uv[0].abs() == 1. || v.uv[1].abs() == 1.);
                }
                if (SAND_MARGIN..=SAND_MARGIN + SAND_COLS).contains(&i)
                    && (SAND_MARGIN..=SAND_MARGIN + SAND_ROWS).contains(&j)
                {
                    let x = ((i - SAND_MARGIN) as f32 / SAND_COLS as f32 - 0.5) * 22.;
                    let z = (j - SAND_MARGIN) as f32 / SAND_ROWS as f32 * 15. - 9.;
                    assert_eq!(v.p, on_bed(x, z));
                    assert_eq!(v.uv, [0., 0.]);
                }
            }
        }
    }
}
