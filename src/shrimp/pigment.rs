//! A two-colour pigment map wrapped around each shell. Cluster positions follow the
//! adult markings; the fine structure is inspired by caridean chromatophores.
use crate::{
    math::Rng,
    population::{SHRIMP, ShrimpProfile},
};
use std::f32::consts::TAU;

pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 512;
const FLANK_HEIGHT: usize = 256;

// Deposit a soft packet of granules. Overlapping deposits leave progressively
// less clear tissue, so a chain can have both a dense core and translucent gaps.
fn deposit(flank: &mut [u8], x: f32, y: f32, radius: f32, opacity: f32) {
    let left = (x - radius).floor().max(0.) as usize;
    let right = ((x + radius).ceil() as usize).min(WIDTH);
    let bottom = (y - radius).floor().max(0.) as usize;
    let top = ((y + radius).ceil() as usize).min(FLANK_HEIGHT);
    for row in bottom..top {
        for col in left..right {
            let dx = col as f32 + 0.5 - x;
            let dy = row as f32 + 0.5 - y;
            let falloff = (1. - (dx * dx + dy * dy) / (radius * radius)).max(0.);
            let pixel = &mut flank[row * WIDTH + col];
            *pixel += ((255 - *pixel) as f32 * opacity * falloff * falloff).round() as u8;
        }
    }
}

fn chromatosome(flank: &mut [u8], rng: &mut Rng, x: f32, y: f32, size: f32) {
    let spread = rng.range(0.65, 1.25);
    let cells = rng.range(3., 8.) as usize;
    for _ in 0..cells {
        let mut angle = rng.range(0., TAU);
        let mut cx = x + rng.range(-0.46, 0.46) * size;
        let mut cy = y + rng.range(-0.38, 0.38) * size;
        deposit(
            flank,
            cx,
            cy,
            size * rng.range(0.65, 1.08),
            rng.range(0.58, 0.95),
        );
        for step in 1..=4 {
            angle += rng.range(-0.45, 0.45);
            let (dy, dx) = angle.sin_cos();
            cx += dx * size * 0.36 * spread;
            cy += dy * size * 0.36 * spread;
            deposit(flank, cx, cy, size * (0.67 - 0.095 * step as f32), 0.50);
        }
    }
}

fn flank_marks(side: u64, dash_bias: f32) -> Vec<u8> {
    let mut flank = vec![0; WIDTH * FLANK_HEIGHT];
    let mut rng = Rng::new(0xa771_da00 + side);
    // Both sides share an individual's tendency to form dashes, but the
    // local positions and extent of individual clusters are independent.
    for (row, band) in [0.24, 0.45, 0.66].into_iter().enumerate() {
        let phase = rng.range(0., TAU);
        let mut x = rng.range(33., 60.);
        while x < 954. {
            let u = x / WIDTH as f32;
            let y = FLANK_HEIGHT as f32 * band
                + 5.5 * (u * 10. + phase).sin()
                + 2.8 * (u * 27. + phase).sin()
                + rng.range(-4., 4.);
            let size = rng.range(3.5, 6.1) * if row == 2 { 0.78 } else { 1. };
            let chain = if row == 1 && rng.f() < dash_bias {
                rng.range(2., 5.) as usize
            } else {
                1
            };
            let mut cy = y;
            for cell_group in 0..chain {
                if cell_group > 0 {
                    x += size * rng.range(1.05, 1.60);
                    cy += rng.range(-1.5, 1.5);
                }
                chromatosome(&mut flank, &mut rng, x, cy, size);
            }
            // Faint satellite marks break up the clear space between rows.
            if rng.f() < 0.48 {
                let sx = x + rng.range(-12., 13.);
                let sy = cy + rng.range(7., 20.);
                chromatosome(&mut flank, &mut rng, sx, sy, size * 0.43);
            }
            x += rng.range(21., 52.) + if row == 0 { 6. } else { 0. };
        }
    }
    flank
}

// One pigment fleck, with a dense centre and soft edges. The circumferential
// coordinate wraps so flecks can cross the mesh seam without splitting.
fn fleck(
    map: &mut [[u8; 2]],
    at: [f32; 2],
    radius: [f32; 2],
    channel: usize,
    strength: f32,
    joint_rng: &mut Rng,
) {
    let [x, y] = at;
    // Thin out whole grains at the same curved margins that shape the mesh.
    // A separate RNG preserves the established pattern on the plates.
    let angle = TAU * y / HEIGHT as f32;
    let (seam, _) = super::abdominal_plate(x / WIDTH as f32, angle.sin());
    if seam > 0. {
        let t = (1. - seam / 0.47).clamp(0., 1.);
        let density = 0.01 + 0.99 * t * t * (3. - 2. * t);
        if joint_rng.f() > density {
            return;
        }
    }
    let [rx, ry] = radius;
    let x0 = (x - rx).floor().max(0.) as usize;
    let x1 = ((x + rx).ceil() as usize).min(WIDTH);
    for row in (y - ry).floor() as i32..(y + ry).ceil() as i32 {
        let dy = (row as f32 + 0.5 - y) / ry;
        let start = row.rem_euclid(HEIGHT as i32) as usize * WIDTH;
        for col in x0..x1 {
            let dx = (col as f32 + 0.5 - x) / rx;
            let coverage = (1. - dx * dx - dy * dy).clamp(0., 1.);
            let pixel = &mut map[start + col][channel];
            *pixel += ((255 - *pixel) as f32 * strength * coverage * coverage.sqrt()).round() as u8;
        }
    }
}

fn stipple(map: &mut [[u8; 2]], individual: u32) {
    let mut rng = Rng::new(0xcab1_53ed + individual as u64);
    let mut joint_rng = Rng::new(0x9a31 + individual as u64);
    let phase = rng.range(0., TAU);
    for _ in 0..64_000 {
        let u = rng.f();
        let v = rng.f();
        let angle = TAU * v;
        let back = 0.5 + 0.5 * angle.sin();
        // A broad shoulder patch blends into the sparser belly and tail.
        let shoulder = (-((u - 0.73) / 0.23).powi(2)).exp();
        let patch = 0.5 + 0.5 * (13. * u + 2.6 * angle.cos() + phase).sin();
        let girth = 0.34 + 0.66 * (0.5 * TAU * u).sin();
        let midline = (-((v - 0.25) / 0.022).powi(2)).exp();
        let dark = girth * (0.055 + 0.12 * shoulder + 0.13 * back * patch) * (1. - 0.68 * midline);
        let pale = girth * (0.045 + 0.15 * back * back + 0.075 * shoulder * (1. - patch));
        let pick = rng.f();
        if pick >= dark + pale {
            continue;
        }
        let channel = usize::from(pick >= dark);
        let size = rng.range(0.95, 2.35);
        let radius = [
            size * rng.range(0.85, 1.2),
            size * rng.range(0.72, 1.05) / girth,
        ];
        fleck(
            map,
            [u * WIDTH as f32, v * HEIGHT as f32],
            radius,
            channel,
            rng.range(0.42, 0.90),
            &mut joint_rng,
        );
    }

    // Use one centreline and taper for all three rows. Scatter each margin
    // independently, close enough to mingle with the edge of the pale grains.
    for side in [0., -1., 1.] {
        let pale = side == 0.;
        let count = if pale { 6_500 } else { 2_650 };
        for _ in 0..count {
            let u = rng.f();
            let ends = (u / 0.055).min((1. - u) / 0.065).clamp(0., 1.);
            if rng.f() > ends {
                continue;
            }
            let centre = HEIGHT as f32 * 0.25 + 0.70 * (39. * u + phase).sin();
            let spread = 6.2 + 1.4 * (19. * u + phase).sin();
            let margin = 3.1 + 0.70 * spread + 0.48 * (30. * u + side + phase).sin();
            let scatter = rng.f() + rng.f() + rng.f() - 1.5;
            let y = centre + side * margin + scatter * if pale { spread } else { 3.1 };
            let size = rng.range(1.05, 2.35) * if pale { 1. } else { 0.84 };
            fleck(
                map,
                [u * WIDTH as f32, y],
                [size, size * rng.range(0.70, 1.06)],
                usize::from(pale),
                rng.range(0.62, 0.98),
                &mut joint_rng,
            );
        }
    }
}

pub fn generate() -> Vec<[u8; 2]> {
    generate_for(SHRIMP)
}

fn generate_for(profiles: &[ShrimpProfile]) -> Vec<[u8; 2]> {
    let mut pixels = vec![[0; 2]; WIDTH * HEIGHT * profiles.len()];
    for (profile, map) in profiles.iter().zip(pixels.chunks_exact_mut(WIDTH * HEIGHT)) {
        stipple(map, profile.pattern);
        let first = 2 * u64::from(profile.pattern);
        let sides = [first, first + 1].map(|side| flank_marks(side, profile.dash_bias));
        // Resample the original lateral spots into the same cylindrical map
        // as the stipple. Preserve the distinctive dashes on each flank.
        for (row, ring) in map.chunks_exact_mut(WIDTH).enumerate() {
            let (sn, cs) = (TAU * (row as f32 + 0.5) / HEIGHT as f32).sin_cos();
            let y =
                ((0.5 + 0.5 * sn) * FLANK_HEIGHT as f32 - 0.5).clamp(0., (FLANK_HEIGHT - 1) as f32);
            let lo = y as usize;
            let hi = (lo + 1).min(FLANK_HEIGHT - 1);
            let flank = &sides[usize::from(cs < 0.)];
            for (col, pixel) in ring.iter_mut().enumerate() {
                let a = flank[lo * WIDTH + col] as f32;
                let b = flank[hi * WIDTH + col] as f32;
                let mark = (a + (b - a) * y.fract()) / 255.;
                pixel[0] += ((255 - pixel[0]) as f32 * mark).round() as u8;
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_a_profile_keeps_existing_markings_and_adds_a_distinct_layer() {
        let mut profiles = SHRIMP.to_vec();
        let next = (0..)
            .find(|&seed| profiles.iter().all(|s| s.pattern != seed))
            .unwrap();
        profiles.push(ShrimpProfile::new(2.5, 0., next));
        let original = generate();
        let expanded = generate_for(&profiles);
        let (old, extra) = expanded.split_at(original.len());
        assert!(old == original);
        assert_eq!(extra.len(), WIDTH * HEIGHT);
        assert!(extra.iter().any(|p| p[0] > 0));
        assert!(
            original
                .chunks_exact(WIDTH * HEIGHT)
                .all(|layer| layer != extra)
        );
    }

    #[test]
    fn both_pigments_thin_out_at_each_abdominal_joint() {
        for profile in SHRIMP {
            let mut map = vec![[0; 2]; WIDTH * HEIGHT];
            stipple(&mut map, profile.pattern);
            let mut joint_sum = 0;
            let mut plate_sum = 0;
            for back in [0.132, 0.219, 0.309, 0.407, 0.510, 0.606] {
                let joint = (back * WIDTH as f32) as usize;
                for (row, channel) in [(HEIGHT / 4, 1), (HEIGHT / 4 - 8, 0), (HEIGHT / 4 + 7, 0)] {
                    let coverage = |x: usize| -> u32 {
                        (row - 2..=row + 2)
                            .flat_map(|y| &map[y * WIDTH + x - 2..=y * WIDTH + x + 2])
                            .map(|pixel| u32::from(pixel[channel]))
                            .sum()
                    };
                    let joint_ink = coverage(joint);
                    let adjacent_ink = coverage(joint - 18) + coverage(joint + 18);
                    // A surviving fleck can cover several texels in one sample.
                    assert!(4 * joint_ink < adjacent_ink);
                    joint_sum += joint_ink;
                    plate_sum += adjacent_ink;
                }
            }
            assert!(20 * joint_sum < plate_sum);
        }
    }

    #[test]
    fn pale_grains_resolve_into_a_band_along_the_back() {
        for profile in SHRIMP {
            let mut map = vec![[0; 2]; WIDTH * HEIGHT];
            stipple(&mut map, profile.pattern);
            // Average contiguous patches as a distant camera would. At full
            // resolution each patch must still contain clear gaps and dense grains.
            for start in (96..900).step_by(64) {
                let mut spine = 0u32;
                let mut adjoining = 0u32;
                let mut lightest = 0;
                let mut clearest = 255;
                for y in HEIGHT / 4 - 4..HEIGHT / 4 + 4 {
                    for x in start..start + 64 {
                        let pale = map[y * WIDTH + x][1];
                        spine += u32::from(pale);
                        adjoining += u32::from(map[(y + 24) * WIDTH + x][1]);
                        lightest = lightest.max(pale);
                        clearest = clearest.min(pale);
                    }
                }
                assert!(spine > 4 * adjoining && spine > 80 * 64 * 8);
                assert!(lightest > 205 && clearest < 95);
                // Each margin should read as a separate dark row after averaging,
                // with individual grains and gaps still visible in the close-up.
                for edge in [HEIGHT / 4 - 8, HEIGHT / 4 + 7] {
                    let mut margin = 0u32;
                    let mut middle = 0u32;
                    let mut outside = 0u32;
                    let mut range = (u8::MAX, u8::MIN);
                    for x in start..start + 64 {
                        for d in 0..3 {
                            let dark = map[(edge + d - 1) * WIDTH + x][0];
                            margin += u32::from(dark);
                            middle += u32::from(map[(HEIGHT / 4 + d - 1) * WIDTH + x][0]);
                            outside +=
                                u32::from(map[(2 * edge - HEIGHT / 4 + d - 1) * WIDTH + x][0]);
                            range = (range.0.min(dark), range.1.max(dark));
                        }
                    }
                    assert!(margin > 3 * middle && margin > 3 * outside);
                    assert!(range.0 < 80 && range.1 > 160);
                }
            }
        }
    }
}
