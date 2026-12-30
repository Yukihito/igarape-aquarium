//! Offline supersampled relief for Asase. Units are high-resolution grid cells.
//! Periodic edges keep mip levels continuous. No image or mesh libraries needed.
use std::{f32::consts::TAU, fs::OpenOptions, io::Write};

const SIZE: usize = 512;
const SS: usize = 3;
const N: usize = SS * SIZE;

struct Random(u32);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
    fn xy(&mut self) -> (f32, f32) {
        (self.next() * N as f32, self.next() * N as f32)
    }
}

struct Grid(Vec<f32>);
impl Grid {
    fn at(x: i32, y: i32) -> usize {
        y.rem_euclid(N as i32) as usize * N + x.rem_euclid(N as i32) as usize
    }
    fn stamp(
        &mut self,
        (x, y): (f32, f32),
        angle: f32,
        r: f32,
        aspect: f32,
        shape: impl Fn(f32, f32, f32) -> f32,
    ) {
        let (s, c) = angle.sin_cos();
        let rx = r * (c.abs() + aspect * s.abs());
        let ry = r * (s.abs() + aspect * c.abs());
        for j in (y - ry).floor() as i32..=(y + ry).ceil() as i32 {
            for i in (x - rx).floor() as i32..=(x + rx).ceil() as i32 {
                let (a, b) = (i as f32 - x, j as f32 - y);
                let u = (a * c + b * s) / r;
                let v = (b * c - a * s) / (r * aspect);
                if u.abs() <= 1. && v.abs() <= 1. {
                    let h = &mut self.0[Self::at(i, j)];
                    *h = shape(u, v, *h);
                }
            }
        }
    }
    fn get(&self, x: i32, y: i32) -> f32 {
        self.0[Self::at(x, y)]
    }

    // Average the two unit triangle normals per cell, so rough regions
    // flatten under minification. B stores a short horizon test.
    fn bake(&self, bytes: &mut Vec<u8>) {
        let mean = self.0.iter().sum::<f32>() / self.0.len() as f32;
        for j in 0..SIZE {
            for i in 0..SIZE {
                let mut n = [0f32; 3];
                let mut h = 0.;
                for y in j * SS..(j + 1) * SS {
                    for x in i * SS..(i + 1) * SS {
                        let (x, y) = (x as i32, y as i32);
                        let a = self.get(x, y);
                        let b = self.get(x + 1, y);
                        let c = self.get(x, y + 1);
                        let d = self.get(x + 1, y + 1);
                        h += a;
                        for (dx, dy) in [(a - b, a - c), (c - d, b - d)] {
                            let z = 1. / (1. + dx * dx + dy * dy).sqrt();
                            n[0] += dx * z;
                            n[1] += dy * z;
                            n[2] += z;
                        }
                    }
                }
                let (x, y) = ((i * SS + 1) as i32, (j * SS + 1) as i32);
                let h = h / (SS * SS) as f32;
                let mut horizon = 0.;
                for (dx, dy) in [
                    (1, 0),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                    (-1, -1),
                ] {
                    let mut slope = 0f32;
                    for r in [3, 7, 15, 31] {
                        slope = slope.max((self.get(x + dx * r, y + dy * r) - h) / (r as f32));
                    }
                    horizon += slope / (1. + slope);
                }
                let scale = 0.5 / (2 * SS * SS) as f32;
                bytes.extend(
                    [
                        0.5 + n[0] * scale,
                        0.5 + n[1] * scale,
                        horizon / 8.,
                        0.5 + (h - mean) * 0.07,
                    ]
                    .map(|v| (255. * v.clamp(0., 1.)).round() as u8),
                );
            }
        }
    }
}

fn main() -> std::io::Result<()> {
    let mut rng = Random(507);
    let mut bytes = Vec::new();
    for layer in 0..3 {
        let mut grid = Grid(vec![0.; N * N]);
        match layer {
            0 => {
                // Faceted aggregate protruding through a binder, graded fines.
                for _ in 0..18000 {
                    let r = 3. + rng.next().powi(4) * 28.;
                    let top = rng.range(0.05, 0.31);
                    let slope = rng.range(-0.17, 0.17);
                    grid.stamp(
                        rng.xy(),
                        rng.next() * TAU,
                        r,
                        rng.range(0.36, 0.96),
                        |u, v, h| {
                            let rim = (1. - u * u - v * v)
                                .min(0.87 - (u * 0.78 + v * 0.72).abs())
                                .min(0.79 - (v - 0.42 * u).abs());
                            h.max(
                                r * (rim * 0.87).min(top + u * slope - 0.16 * (v + 0.21 * u).abs()),
                            )
                        },
                    );
                }
            }
            1 => {
                // Clusters of overlapping, cupped moss leaflets with raised tips.
                for _ in 0..690 {
                    let (x, y) = rng.xy();
                    let phase = rng.next() * TAU;
                    for k in 0..17 {
                        let a = phase + k as f32 * 2.39996 + rng.range(-0.23, 0.23);
                        let r = rng.range(9., 24.);
                        let d = r * (2. - 0.095 * k as f32);
                        let tip = rng.range(1., 4.);
                        grid.stamp(
                            (x + d * a.cos(), y + d * a.sin()),
                            a,
                            r,
                            rng.range(0.19, 0.43),
                            |u, v, h| {
                                let lip = 1. - u * u - (v * (1. + 0.4 * u) + 0.16 * u * u).powi(2);
                                h.max(
                                    (lip * r * 1.8)
                                        .min(2. + tip * u + 1.6 * v.abs() + 0.29 * k as f32),
                                )
                            },
                        )
                    }
                }
            }
            _ => {
                // Short pleats, rounded on the outer flank, pinched in the fold.
                for _ in 0..1850 {
                    let r = rng.range(12., 105.);
                    let amp = rng.range(0.25, 1.65);
                    let bow = rng.range(-0.52, 0.52);
                    grid.stamp(
                        rng.xy(),
                        TAU * 0.25 + rng.range(-0.42, 0.42),
                        r,
                        rng.range(5., 13.) / r,
                        |u, v, h| {
                            let q = v + bow * u * u;
                            let fold =
                                0.73 * (-6. * (q - 0.31).powi(2)).exp() - (-19. * q * q).exp();
                            h + amp * fold * (1. - u * u).powi(2) * (1. - v * v).powi(2)
                        },
                    )
                }
                for _ in 0..14500 {
                    let r = rng.range(1.8, 6.);
                    grid.stamp(rng.xy(), rng.next() * TAU, r, 0.74, |u, v, h| {
                        h + 0.24 * (1. - u * u - v * v).max(0.).powi(2)
                    })
                }
            }
        }
        grid.bake(&mut bytes);
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(std::env::args().nth(1).expect("new output path"))?
        .write_all(&bytes)
}
