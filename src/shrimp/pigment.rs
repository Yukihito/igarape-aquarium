//! A static optical-density map for each flank. Cluster positions follow the
//! adult markings; the fine structure is inspired by caridean chromatophores.
use crate::math::Rng;
use std::f32::consts::TAU;

pub const WIDTH: usize = 1024;
pub const HEIGHT: usize = 256;
pub const FLANKS: usize = 2 * super::COUNT;

// Deposit a soft packet of granules. Overlapping deposits leave progressively
// less clear tissue, so a chain can have both a dense core and translucent gaps.
fn deposit(flank: &mut [u8], x: f32, y: f32, radius: f32, opacity: f32) {
    let left = (x - radius).floor().max(0.) as usize;
    let right = ((x + radius).ceil() as usize).min(WIDTH);
    let bottom = (y - radius).floor().max(0.) as usize;
    let top = ((y + radius).ceil() as usize).min(HEIGHT);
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

pub fn generate() -> Vec<u8> {
    let mut pixels = vec![0; WIDTH * HEIGHT * FLANKS];
    for (side, flank) in pixels.chunks_exact_mut(WIDTH * HEIGHT).enumerate() {
        let mut rng = Rng::new(0xa771_da00 + side as u64);
        // Both sides share an individual's tendency to form dashes, but the
        // local positions and extent of individual clusters are independent.
        let dash_bias = [0.81, 0.21, 0.64, 0.34][side / 2];
        for (row, band) in [0.24, 0.45, 0.66].into_iter().enumerate() {
            let phase = rng.range(0., TAU);
            let mut x = rng.range(33., 60.);
            while x < 954. {
                let u = x / WIDTH as f32;
                let y = HEIGHT as f32 * band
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
                    chromatosome(flank, &mut rng, x, cy, size);
                }
                // Faint satellite marks break up the clear space between rows.
                if rng.f() < 0.48 {
                    let sx = x + rng.range(-12., 13.);
                    let sy = cy + rng.range(7., 20.);
                    chromatosome(flank, &mut rng, sx, sy, size * 0.43);
                }
                x += rng.range(21., 52.) + if row == 0 { 6. } else { 0. };
            }
        }
    }
    pixels
}
