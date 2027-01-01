//! Render the measured fields. All spatial derivatives are in D, U units.
//! Tracers have no influence on the liquid or on the force measurement.
use std::io::{self, Write};

// Compile with --cfg foil for the cropped two-stroke recording.
const FOIL: bool = cfg!(foil);
const W: usize = if FOIL { 200 } else { 440 };
const HEIGHT: f32 = if FOIL { 4. } else { 4.1 };
const QUANT: f32 = if FOIL { 4096. } else { 8192. };
const H: usize = if FOIL { 80 } else { 82 };
const NX: usize = 1280;
const NY: usize = if FOIL { 512 } else { 448 };
const SCALE: f32 = NY as f32 / HEIGHT;
const END: f32 = NX as f32 / SCALE;
const FRAMES: usize = if FOIL { 240 } else { 480 };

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
    assert_eq!(bytes.len(), (FRAMES / 3 + 1) * W * H * 4);
    bytes
        .chunks_exact(4)
        .map(|a| Water {
            u: i16::from_le_bytes([a[0], a[1]]) as f32 / QUANT,
            v: i16::from_le_bytes([a[2], a[3]]) as f32 / QUANT,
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
                f[i + W].u + if FOIL { -f[i].u } else { f[i].u }
            } else if y == H - 1 {
                (if FOIL { f[i].u } else { -f[i].u }) - f[i - W].u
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

struct Body {
    y: f32,
    sn: f32,
    cs: f32,
    dt: f32,
}
impl Body {
    fn at(t: usize, motion: &[[f32; 3]]) -> Self {
        if !FOIL {
            return Self {
                y: 2.,
                sn: 0.,
                cs: 1.,
                dt: 1. / 30.,
            };
        }
        let i = t / 3;
        let value =
            |j: usize| motion[i][j] + (motion[i + 1][j] - motion[i][j]) * (t % 3) as f32 / 3.;
        let (sn, cs) = value(2).sin_cos();
        Self {
            y: 2. + value(1),
            sn,
            cs,
            dt: 1. / (120. * value(0)),
        }
    }
    fn distance(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x - 2., y - self.y);
        if !FOIL {
            return (x * x + y * y).sqrt() - 0.5;
        }
        let a = x * self.cs + y * self.sn - 0.25;
        let b = y * self.cs - x * self.sn;
        (4. * a * a + 156.25 * b * b - 1.)
            / ((8. * a).powi(2) + (312.5 * b).powi(2)).sqrt().max(0.0001)
    }
}

fn paint(
    body: &Body,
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
        if p.life <= 0.
            || p.x >= END
            || p.x < 0.
            || !(0. ..HEIGHT).contains(&p.y)
            || body.distance(p.x, p.y) < 0.
        {
            p.x = if t > 0 && p.x >= END {
                0.
            } else {
                rand() * END
            };
            p.y = rand() * HEIGHT;
            p.life = 15. + rand() * 110.;
            if body.distance(p.x, p.y) < 0. {
                continue;
            }
        }
        let a = sample(f, p.x, p.y);
        let b = sample(f, p.x + a.u * body.dt * 0.5, p.y + a.v * body.dt * 0.5);
        let count = (b.u.hypot(b.v) * SCALE * body.dt).ceil().max(1.) as usize;
        for k in 0..count {
            let dt = k as f32 * body.dt / count as f32;
            let x = (p.x + dt * b.u) * SCALE;
            let y = (HEIGHT - p.y - dt * b.v) * SCALE;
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
        p.x += b.u * body.dt;
        p.y += b.v * body.dt;
        p.life -= 1.;
    }
    for (i, pixel) in image.chunks_exact_mut(3).enumerate() {
        let x = ((i % NX) as f32 + 0.5) / SCALE;
        let y = HEIGHT - ((i / NX) as f32 + 0.5) / SCALE;
        let r = body.distance(x, y);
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
            let disk = if FOIL && (x - 2.).powi(2) + (y - body.y).powi(2) < 0.0012 {
                [255., 216., 114.][j]
            } else if r > -0.020 {
                220.
            } else {
                backdrop[j] + 11. + 10. * (y - x)
            };
            pixel[j] = (disk + (water - disk) * ((r + 0.005) * SCALE).clamp(0., 1.)) as u8;
        }
    }
}
fn main() -> io::Result<()> {
    let raw = read(&std::fs::read(std::env::args().nth(1).unwrap())?);
    let mut motion = Vec::new();
    if FOIL {
        let log = std::fs::read_to_string(std::env::args().nth(2).unwrap())?;
        for line in log.lines().skip(561) {
            let cols: Vec<_> = line.split(',').collect();
            let value = |j: usize| cols[j].parse::<f32>().unwrap();
            motion.push([value(5), value(8), value(9)]);
        }
        assert_eq!(motion.len(), 81);
    }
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
            &Body::at(t, &motion),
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
