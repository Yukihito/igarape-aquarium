use crate::{
    math::{Rng, V},
    mesh::{Mesh, Skin},
};
use std::f32::consts::{PI, TAU};

// These two branch tips and two foreground plant clumps are also landmarks for fish.
const LEFT_BRANCH: (f32, f32, V, f32) = (-4.1, 0.28, V(3.25, 2.14, -0.68), 0.30);
const RIGHT_BRANCH: (f32, f32, V, f32) = (4.05, -0.67, V(-1.85, 1.10, 0.77), 0.17);
const LEFT_PLANTS: (f32, f32, f32, f32, bool) = (-2.2, 0.75, 0.42, 0.67, false);
const RIGHT_PLANTS: (f32, f32, f32, f32, bool) = (3.52, 1.31, 0.54, 0.88, true);

// Root positions shared by the rendered shelter plants and retreat navigation.
pub const SHRIMP_ROOTS: [V; 3] = [V(1.95, 0., 0.86), V(-0.74, 0., 1.54), V(0.87, 0., -2.97)];
pub fn angelfish_landmarks() -> [V; 4] {
    let tip = |(x, z, direction, _)| on_bed(x, z) - V::UP * 0.16 + direction;
    let foliage = |(x, z, _, height, _)| on_bed(x, z) + V::UP * height;
    [
        tip(LEFT_BRANCH),
        tip(RIGHT_BRANCH),
        foliage(LEFT_PLANTS),
        foliage(RIGHT_PLANTS),
    ]
}

pub fn bed(x: f32, z: f32) -> f32 {
    let path = 0.7 + (z * 0.56).sin() * 1.35;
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
        skin.v(point(u, v), n, u, v, 0.)
    });
}

// Tapering wood follows a crooked centreline. Child branches begin inside their parent.
fn limb(mesh: &mut Mesh, rng: &mut Rng, start: V, dir: V, radius: f32, depth: u8) {
    let side = V(
        rng.range(-0.4, 0.4),
        rng.range(-0.28, 0.34),
        rng.range(-0.5, 0.5),
    ) * dir.len()
        * 0.35;
    let q = rng.range(0., TAU);
    let center = |t: f32| {
        start
            + dir * t
            + side * (PI * t).sin()
            + V(0.08, 0.12, 0.08) * ((t * TAU + q).sin() - q.sin()) * dir.len() * 0.66
    };
    let skin = Skin::new(2, V(rng.range(0.76, 1.04), 0.91, 0.81));
    mesh.patch(13, 13, |u, t| {
        let axis = (center(t + 0.002) - center(t - 0.002)).unit();
        let b = axis
            .cross(if axis.1.abs() > 0.95 {
                V(1., 0., 0.)
            } else {
                V::UP
            })
            .unit();
        let a = axis.cross(b);
        let angle = TAU * u + 0.6 * t;
        let normal = b * angle.cos() + a * angle.sin();
        let ridges =
            1. + 0.10 * (angle * 5. + q + t * 2.).sin() + 0.055 * (angle * 9. - 3. * t).cos();
        let rad = radius * (1. - 0.985 * t).powf(0.70) * ridges;
        skin.v(center(t) + normal * rad, normal, u, t, 0.)
    });
    if depth == 0 {
        return;
    }
    for j in 0..if depth >= 2 { 4 } else { 2 } {
        let t = 0.19 + (j as f32 + rng.range(0., 0.40)) * if depth >= 2 { 0.19 } else { 0.32 };
        let v = V(
            dir.0 * rng.range(0.17, 0.57) + rng.range(-0.53, 0.53),
            rng.range(-0.04, 0.58) * dir.len(),
            dir.2 * 0.30 + rng.range(-0.7, 0.7),
        );
        let child_radius = radius * (1. - t) * rng.range(0.40, 0.67);
        limb(mesh, rng, center(t), v, child_radius, depth - 1);
    }
}

fn leaf(mesh: &mut Mesh, root: V, reach: V, width: f32, arch: f32, twist: f32, skin: Skin) {
    let flat = V(reach.0, 0., reach.2).unit();
    let side = V(-flat.2, 0., flat.0);
    let kind = skin.mat;
    let surface = |u: f32, t: f32| {
        let a = (2. * u - 1.) * width;
        let profile = (PI * t)
            .sin()
            .max(0.)
            .powf(if kind == 4 { 0.64 } else { 0.48 });
        let w = a * (profile + 0.022) * (1. + 0.038 * (t * 38. + twist * 2.).sin());
        let angle = twist * t + 0.22 * (4.4 * t).sin();
        root + reach * t
            + V::UP * (arch * (PI * t).sin())
            + side * (w * angle.cos())
            + V::UP * (w * angle.sin() - a.abs() * profile * 0.32)
            + flat * (0.14 * a.abs() * profile)
    };
    mesh.patch(
        if kind == 4 { 4 } else { 2 },
        if kind == 4 { 7 } else { 8 },
        |u, t| {
            let n = (surface(u + 0.003, t) - surface(u - 0.003, t))
                .cross(surface(u, (t + 0.002).min(1.)) - surface(u, (t - 0.002).max(0.)))
                .unit();
            skin.v(surface(u, t), n, u, t, t * t * reach.len().min(2.5))
        },
    );
}

fn rosette(mesh: &mut Mesh, rng: &mut Rng, root: V, scale: f32, kind: u8, number: usize) {
    let phase = rng.f() * TAU;
    for j in 0..number {
        let a = phase + j as f32 * 2.40 + rng.range(-0.20, 0.2);
        let length = scale * rng.range(0.55, 1.2);
        let spread = length * rng.range(0.23, 0.83);
        let height = length * rng.range(0.38, 1.);
        let width = length
            * if kind == 4 {
                rng.range(0.095, 0.19)
            } else {
                rng.range(0.014, 0.048)
            };
        let tint = V(
            rng.range(0.67, 1.24),
            rng.range(0.78, 1.08),
            rng.range(0.72, 1.08),
        );
        leaf(
            mesh,
            root,
            V(a.cos() * spread, height, a.sin() * spread),
            width,
            length * rng.range(0.10, 0.34),
            rng.range(-1.3, 1.3),
            Skin::new(kind, tint),
        );
    }
}

// Opposite pairs of leaves grow from each node on the smaller stem plants.
fn stem_patch(mesh: &mut Mesh, rng: &mut Rng, center: V, spread: f32, height: f32, warm: bool) {
    for _ in 0..34 {
        let a = rng.range(0., TAU);
        let d = spread * rng.f().sqrt();
        let root = on_bed(center.0 + d * a.cos(), center.2 + d * a.sin());
        let h = height * (1. - 0.28 * d / spread) * rng.range(0.54, 1.14);
        let bend = V(a.cos() * 0.21, 0., a.sin() * 0.21) + V(0.12, 0., 0.04);
        let at = |v: f32| root + V::UP * h * v + bend * v * v * h;
        let stem = Skin::new(11, V(0.8, 0.91, 0.72));
        mesh.patch(4, 3, |u, t| {
            let n = V((TAU * u).cos(), 0., (TAU * u).sin());
            stem.v(at(t) + n * (0.009 - 0.005 * t), n, u, t, t * t * 0.13)
        });
        let nodes = (h / 0.13).clamp(5., 16.) as usize;
        let phase = rng.f() * TAU;
        for j in 1..=nodes {
            let t = j as f32 / nodes as f32;
            let size = (0.23 + 0.11 * h) * (1. - 0.65 * t * t) * rng.range(0.76, 1.12);
            let angle = phase + j as f32 * 1.72;
            for flip in [-1., 1.] {
                let reach = V(
                    flip * size * angle.cos(),
                    size * (0.36 + 0.51 * t),
                    flip * size * angle.sin(),
                );
                let tint = if warm {
                    V(1.28 + t * 0.6, 0.72 + t * 0.07, 0.61)
                } else {
                    V(0.95 + t * 0.24, 1.03, 0.72)
                };
                leaf(
                    mesh,
                    at(t),
                    reach,
                    size * 0.25,
                    size * 0.21,
                    flip * 0.56,
                    Skin::new(12, tint),
                );
            }
        }
    }
}

pub fn build(mesh: &mut Mesh) {
    let mut rng = Rng::new(0xada6_2026);
    let sand = Skin::new(0, V(1., 1., 1.));
    mesh.patch(SAND_COLS, SAND_ROWS, |u, v| {
        let x = (u - 0.5) * 22.;
        let z = v * 15. - 9.;
        sand.v(
            on_bed(x, z),
            V(
                bed(x - 0.01, z) - bed(x + 0.01, z),
                0.02,
                bed(x, z - 0.01) - bed(x, z + 0.01),
            )
            .unit(),
            x,
            z,
            0.,
        )
    });
    // Main outcrops flank a winding channel of open pale sand.
    let groups = [
        (-3.55, 0.2, 1.25),
        (-2.25, -0.4, 0.87),
        (-4.8, -1.7, 1.38),
        (3.48, -0.72, 1.04),
        (4.65, 0.70, 1.16),
        (2.48, -1.68, 0.68),
        (-0.9, -3.94, 0.64),
    ];
    for (x, z, s) in groups {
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
    for _ in 0..1250 {
        let (x, z) = (rng.range(-8., 8.), rng.range(-7., 4.5));
        let s = rng.range(0.014, 0.13).powf(1.18);
        let tint = rng.range(0.60, 1.1);
        mesh.ellipsoid(
            on_bed(x, z),
            V(s, s * rng.range(0.35, 0.84), s * rng.range(0.60, 1.30)),
            Skin::new(10, V(tint, rng.range(0.84, 1.08), 0.93)),
            8,
        );
    }
    let wood = [
        LEFT_BRANCH,
        (-3.9, -0.69, V(1.83, 3.46, -0.42), 0.27),
        (-3.15, 0.24, V(2.69, 0.73, 0.42), 0.18),
        (4.14, -1.15, V(-2.99, 2.28, -0.70), 0.26),
        RIGHT_BRANCH,
        (-4.8, -2.9, V(2.18, 2.95, -0.35), 0.22),
    ];
    for (x, z, d, r) in wood {
        limb(mesh, &mut rng, on_bed(x, z) - V::UP * 0.16, d, r, 2);
    }
    for _ in 0..245 {
        let (x, z) = (rng.range(-8., 8.), rng.range(-7.3, 1.5));
        if z > -3.4 && (x - 0.7 - (z * 0.56).sin() * 1.35).abs() < 2.0 {
            continue;
        }
        let h = if z < -3.0 {
            rng.range(1.35, 4.45)
        } else {
            rng.range(0.6, 1.7)
        };
        rosette(mesh, &mut rng, on_bed(x, z), h, 3, 8);
    }
    for (x, z, s) in groups {
        for _ in 0..14 {
            let a = rng.f() * TAU;
            let d = s * rng.range(0.62, 1.47);
            let root = on_bed(x + d * a.cos(), z + d * a.sin());
            let h = rng.range(0.35, 0.87);
            rosette(mesh, &mut rng, root, h, 4, 7);
        }
    }
    for _ in 0..750 {
        let (x, z) = (rng.range(-7.8, 7.8), rng.range(-4.0, 4.2));
        let edge = (x - 0.7 - (z * 0.56).sin() * 1.35).abs();
        if edge < 1.45 || (3.8 * x + 1.8 * z).sin() + 0.8 * (2.3 * z - x).cos() < -0.35 {
            continue;
        }
        let h = rng.range(0.12, 0.42);
        rosette(mesh, &mut rng, on_bed(x, z), h, 3, 5);
    }
    for (x, z, r, h, warm) in [
        (-3.4, -0.80, 0.84, 1.95, true),
        (-2.36, -1.04, 0.81, 1.46, false),
        (3.05, -1.46, 0.89, 1.94, true),
        (4.07, -0.21, 0.67, 1.30, false),
        (-1.83, -3.7, 0.90, 1.91, false),
        (1.23, -4.8, 1.08, 2.72, false),
        (-5.9, -2.3, 0.8, 2.12, false),
        (5.8, -2.7, 0.80, 2.40, false),
        LEFT_PLANTS,
        RIGHT_PLANTS,
    ] {
        stem_patch(mesh, &mut rng, V(x, 0., z), r, h, warm);
    }
    // Mature outer leaves arch over the channel. Their high tips provide shade
    // above bare sand, while the crown remains dense.
    for (site, spread) in SHRIMP_ROOTS.into_iter().zip([
        V(-0.98, 0.48, 0.38),
        V(1.03, 0.53, 0.24),
        V(-0.35, 0.51, 0.95),
    ]) {
        let root = on_bed(site.0, site.2);
        rosette(mesh, &mut rng, root, 0.59, 4, 9);
        let side = V(-spread.2, 0., spread.0).unit();
        for offset in [-0.21, 0.18] {
            leaf(
                mesh,
                root,
                spread + side * offset,
                0.105,
                0.38,
                offset * 2.,
                Skin::new(4, V(0.84, 0.94, 0.79)),
            );
        }
    }
}
