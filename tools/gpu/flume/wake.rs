//! Render the measured fields. All spatial derivatives are in D, U units.
//! Tracers have no influence on the liquid or on the force measurement.
use std::io::{self, Write};

const W: usize = 440;
const H: usize = 82;
const NX: usize = 1280;
const NY: usize = 448;
const SCALE: f32 = NY as f32 / 4.1;
const END: f32 = NX as f32 / SCALE;
const FRAMES: usize = 480;

#[derive(Clone, Copy, Default)]
struct Water {
    u: f32,
    v: f32,
    spin: f32,
}
impl Water {
    fn mix(self, other: Self, f: f32) -> Self {
        Self {
            u: self.u + (other.u - self.u) * f,
            v: self.v + (other.v - self.v) * f,
            spin: self.spin + (other.spin - self.spin) * f,
        }
    }
}
fn read(bytes: &[u8]) -> Vec<Water> {
    assert_eq!(bytes.len(), 161 * W * H * 4);
    bytes
        .chunks_exact(4)
        .map(|a| Water {
            u: i16::from_le_bytes([a[0], a[1]]) as f32 / 8192.,
            v: i16::from_le_bytes([a[2], a[3]]) as f32 / 8192.,
            spin: 0.,
        })
        .collect()
}
fn field(raw: &[Water], t: usize) -> Vec<Water> {
    let mut f = vec![Water::default(); W * H];
    let offset = t / 3 * W * H;
    for (i, a) in f.iter_mut().enumerate() {
        *a = raw[offset + i].mix(raw[offset + W * H + i], (t % 3) as f32 / 3.);
    }
    for y in 0..H {
        for x in 0..W {
            let i = y * W + x;
            let dv = f[i + usize::from(x < W - 1)].v - f[i - usize::from(x > 0)].v;
            let du = if y == 0 {
                f[i + W].u + f[i].u
            } else if y == H - 1 {
                -f[i].u - f[i - W].u
            } else {
                f[i + W].u - f[i - W].u
            };
            f[i].spin = (dv - du) * 10.;
        }
    }
    f
}
fn sample(f: &[Water], x: f32, y: f32) -> Water {
    let a = (x * 20. - 0.5).clamp(0., W as f32 - 1.001);
    let b = (y * 20. - 0.5).clamp(0., H as f32 - 1.001);
    let i = b as usize * W + a as usize;
    f[i].mix(f[i + 1], a.fract())
        .mix(f[i + W].mix(f[i + W + 1], a.fract()), b.fract())
}

#[derive(Clone, Copy)]
struct Dot {
    x: f32,
    y: f32,
    life: f32,
}

fn inside(x: f32, y: f32) -> bool {
    (x - 2.).powi(2) + (y - 2.).powi(2) < 0.25
}

fn paint(
    f: &[Water],
    dots: &mut [Dot],
    trail: &mut [f32],
    rng: &mut u32,
    t: usize,
    image: &mut [u8],
) {
    let mut rand = || {
        *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (*rng >> 8) as f32 / 16777216.
    };
    for b in trail.iter_mut() {
        *b *= 0.81;
    }
    for p in dots {
        if p.life <= 0. || p.x >= END || p.x < 0. || !(0. ..4.1).contains(&p.y) || inside(p.x, p.y)
        {
            p.x = if t > 0 && p.x >= END {
                0.
            } else {
                rand() * END
            };
            p.y = rand() * 4.1;
            p.life = 15. + rand() * 110.;
            if inside(p.x, p.y) {
                continue;
            }
        }
        let a = sample(f, p.x, p.y);
        let b = sample(f, p.x + a.u / 60., p.y + a.v / 60.);
        let count = (b.u.hypot(b.v) * SCALE / 30.).ceil().max(1.) as usize;
        for k in 0..count {
            let dt = k as f32 / (count as f32 * 30.);
            let x = (p.x + dt * b.u) * SCALE;
            let y = (4.1 - p.y - dt * b.v) * SCALE;
            if x < 0. || y < 0. || x >= (NX - 1) as f32 || y >= (NY - 1) as f32 {
                continue;
            }
            let i = x as usize + y as usize * NX;
            let (a, b) = (x.fract(), y.fract());
            let power = 0.74 * p.life.min(8.) / 8.;
            trail[i] += (1. - a) * (1. - b) * power;
            trail[i + 1] += a * (1. - b) * power;
            trail[i + NX] += (1. - a) * b * power;
            trail[i + NX + 1] += a * b * power;
        }
        p.x += b.u / 30.;
        p.y += b.v / 30.;
        p.life -= 1.;
    }
    for (i, pixel) in image.chunks_exact_mut(3).enumerate() {
        let x = ((i % NX) as f32 + 0.5) / SCALE;
        let y = 4.1 - ((i / NX) as f32 + 0.5) / SCALE;
        let r = ((x - 2.).powi(2) + (y - 2.).powi(2)).sqrt();
        let a = sample(f, x, y);
        let tint = if a.spin > 0. {
            [255., 125., 66.]
        } else {
            [35., 210., 230.]
        };
        let gain = (a.spin.abs() * 0.37).min(1.);
        let glow = ((a.spin.abs() - 2.7) * 0.085).clamp(0., 0.71);
        let backdrop = [6., 18., 32.];
        let ink = trail[i].min(0.95);
        for j in 0..3 {
            let shade = backdrop[j] + (tint[j] - backdrop[j]) * gain;
            let fog = shade + (249. - shade) * glow;
            let water = fog + (245. - fog) * ink;
            let disk = if r > 0.48 {
                220.
            } else {
                backdrop[j] + 11. + 10. * (y - x)
            };
            pixel[j] = (disk + (water - disk) * ((r - 0.495) * SCALE).clamp(0., 1.)) as u8;
        }
    }
}
fn main() -> io::Result<()> {
    let raw = read(&std::fs::read(std::env::args().nth(1).unwrap())?);
    let mut dots = vec![
        Dot {
            x: 0.,
            y: 0.,
            life: 0.
        };
        6600
    ];
    let mut trail = vec![0.; NX * NY];
    let mut image = vec![0; NX * NY * 3];
    let mut rng = 74;
    let mut out = io::stdout().lock();
    for t in 0..FRAMES {
        paint(
            &field(&raw, t),
            &mut dots,
            &mut trail,
            &mut rng,
            t,
            &mut image,
        );
        out.write_all(&image)?;
    }
    Ok(())
}
