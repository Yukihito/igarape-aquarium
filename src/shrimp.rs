//! Amano shrimp graze in separate patches of the open sand channel.
mod gait;
pub mod pigment;
mod refuge;
use crate::{
    math::V,
    mesh::{Mesh, Skin},
};
pub use gait::{Foragers, LegRig};
use std::f32::consts::{PI, TAU};

struct Patch {
    x: f32,
    z: f32,
    scale: f32,
    phase: f32,
}
const PATCHES: [Patch; 4] = [
    Patch {
        x: 0.54,
        z: 0.40,
        scale: 0.65,
        phase: 0.0,
    },
    Patch {
        x: 1.48,
        z: -0.36,
        scale: 0.50,
        phase: 2.5,
    },
    Patch {
        x: -0.48,
        z: -1.12,
        scale: 0.56,
        phase: 4.1,
    },
    Patch {
        x: 0.68,
        z: -2.16,
        scale: 0.45,
        phase: 1.6,
    },
];

pub const COUNT: usize = PATCHES.len();
const SHELL: u8 = 13;
const DETAIL: u8 = 14;
const FEELER: u8 = 15;
const WALKING_LEG: u8 = 16;
const FEEDING_LEG: u8 = 17;
const SWIMMERET: u8 = 18;
const TAIL_FAN: u8 = 19;
const FOOD_FLAKE: u8 = 21;
const VISCERA: u8 = 22;
pub(super) const EYESTALK: u8 = 23;
pub(super) const ROSTRUM: u8 = 24;
const EYE: V = V(0.321, 0.290, 0.095);

// The ring profile follows the low tail, arched abdomen and deeper carapace.
// Each station specifies centre height, vertical radius and half width.
const PROFILE: [V; 12] = [
    V(0.109, 0.015, 0.018),
    V(0.128, 0.037, 0.033),
    V(0.163, 0.047, 0.045),
    V(0.204, 0.058, 0.060),
    V(0.240, 0.073, 0.077),
    V(0.257, 0.090, 0.089),
    V(0.257, 0.109, 0.097),
    V(0.247, 0.124, 0.103),
    V(0.238, 0.122, 0.099),
    V(0.233, 0.102, 0.087),
    V(0.237, 0.069, 0.070),
    V(0.238, 0.018, 0.026),
];
fn shell_point(u: f32, v: f32) -> V {
    let u = u.clamp(0., 1.);
    let index = u * (PROFILE.len() - 1) as f32;
    let i = (index as usize).min(PROFILE.len() - 2);
    let V(y, h, w) = PROFILE[i].lerp(PROFILE[i + 1], index - i as f32);
    let ring = if u < 0.56 {
        1. - 0.065 * ((u / 0.56 * 6.) * PI).cos().powi(12)
    } else {
        1.
    };
    let (s, c) = (v.rem_euclid(1.) * TAU).sin_cos();
    V(-0.49 + 0.87 * u, y + h * s * ring, w * c * ring)
}

// The centreline and radius are interpolated together so adjacent limb
// sections share a ring. Motion weights go from the fixed joint to the tip.
fn filament(mesh: &mut Mesh, skin: Skin, nodes: &[(V, f32)], phase: f32) {
    let last = nodes.len() - 1;
    mesh.patch(7, last, |u, v| {
        let i = (v * last as f32).round() as usize;
        let tangent = (nodes[(i + 1).min(last)].0 - nodes[i.saturating_sub(1)].0).unit();
        let side = tangent.cross(V(0., 0., 1.)).unit();
        let normal = side * (u * TAU).cos() + tangent.cross(side) * (u * TAU).sin();
        let radius = nodes[i].1;
        skin.v(nodes[i].0 + normal * radius, normal, phase, v, v * v)
    });
}

fn tail_fan(mesh: &mut Mesh, skin: Skin) {
    for lane in -2_i32..=2 {
        let spread = lane as f32 * 0.062;
        mesh.patch(4, 10, |u, t| {
            let w = (2. * u - 1.) * (0.010 + 0.030 * (PI * t).sin().max(0.).sqrt());
            let p = V(
                -0.45 - (0.20 - 0.017 * lane.abs() as f32) * t,
                0.110 - 0.054 * t + 0.012 * (PI * t).sin() - w.abs() * 0.16,
                spread * (0.15 + 0.85 * t) + w,
            );
            skin.v(p, V::UP, u, t, 0.)
        });
    }
}

fn model(mesh: &mut Mesh, id: usize, index: usize) {
    let skin = |mat, tint| Skin {
        mat,
        animal: id as i16,
        tint,
    };
    tail_fan(mesh, skin(TAIL_FAN, V(0.57, 0.58, 0.46)));

    // The stomach sits above and forward of paired lobes of the digestive gland.
    // Keep these volumes inside the shell so their silhouettes shift in parallax.
    let organ = |tint| skin(VISCERA, tint);
    let olive = V(0.47, 0.41 + 0.012 * index as f32, 0.235);
    mesh.ellipsoid(
        V(0.227, 0.270, 0.),
        V(0.064, 0.041, 0.042),
        organ(V(0.52, 0.39, 0.23)),
        24,
    );
    for side in [-1., 1.] {
        for (center, radii, shade) in [
            (V(0.128, 0.244, 0.031), V(0.088, 0.035, 0.029), 1.0),
            (V(0.084, 0.224, 0.035), V(0.071, 0.028, 0.027), 0.84),
            (V(0.175, 0.220, 0.037), V(0.053, 0.032, 0.026), 1.10),
        ] {
            let point = |u: f32, t: f32| {
                let t = t.clamp(0., 1.);
                let (sn, cs) = (TAU * u).sin_cos();
                let taper = (PI * t).sin().max(0.).powf(0.65) * (0.77 + 0.23 * t);
                let lobed = taper
                    * (1. + 0.12 * (3. * TAU * u + 4. * t).cos() + 0.09 * (19. * t + sn).sin());
                V(
                    center.0 + radii.0 * (2. * t - 1.),
                    center.1 + radii.1 * (sn * lobed + 0.34 * (2. * t - 1.)),
                    side * (center.2 + radii.2 * (cs * lobed + 0.18 * (t * PI).sin())),
                )
            };
            mesh.patch(20, 24, |u, t| {
                let n = (point(u + 0.001, t) - point(u - 0.001, t))
                    .cross(point(u, t + 0.001) - point(u, t - 0.001))
                    .unit()
                    * -side;
                organ(olive * shade).v(point(u, t), n, u, t, 0.)
            });
        }
    }
    let gut: Vec<_> = (0..=36)
        .map(|i| {
            let t = i as f32 / 36.;
            let u = 0.035 + 0.75 * t;
            let top = shell_point(u, 0.25);
            let middle = shell_point(u, 0.);
            (
                V(
                    top.0,
                    middle.1 + 0.45 * (top.1 - middle.1),
                    0.002 * (t * 7.).sin(),
                ),
                0.0026 + 0.0047 * t.sqrt(),
            )
        })
        .collect();
    filament(mesh, organ(V(0.37, 0.30, 0.19)), &gut, 0.);
    for side in [-1., 1.] {
        let point = |x, y, z| V(x, y, z * side);
        let eye = point(EYE.0, EYE.1, EYE.2);
        mesh.ellipsoid(
            eye,
            V(0.021, 0.023, 0.022),
            skin(DETAIL, V(0.069, 0.060, 0.043)),
            16,
        );
        mesh.ellipsoid(
            eye + point(0.008, 0.010, 0.016),
            V(0.006, 0.006, 0.004),
            skin(DETAIL, V(0.90, 0.91, 0.78)),
            10,
        );
        for pair in 0..2 {
            let slot = claw_slot(index, side, pair);
            // A flake sits between the closed brushes until it reaches the mouth.
            let flake = skin(FOOD_FLAKE, V(0.91, 0.45, 0.15));
            mesh.patch(8, 6, |u, v| {
                let (s, c) = (TAU * u).sin_cos();
                let (y, h) = ((v - 0.5) * PI).sin_cos();
                let n = V(h * c, y, h * s);
                let mut vert = flake.v(n, n, slot, 5., 0.);
                vert.jaw_gill[0] = 0.;
                vert
            });
        }
    }
}

// Cross-sections share the shell's longitudinal and circumferential UVs.
fn head_cuticle(mesh: &mut Mesh, skin: Skin, section: impl Fn(f32) -> (V, f32, f32)) {
    let point = |t: f32, v: f32| {
        let (center, height, width) = section(t.clamp(0., 1.));
        let axis = (section((t + 0.001).min(1.)).0 - section((t - 0.001).max(0.)).0).unit();
        let lateral = axis.cross(V::UP).unit();
        let up = lateral.cross(axis);
        let (sin, cos) = (v * TAU).sin_cos();
        center + up * (sin * height) + lateral * (cos * width)
    };
    mesh.patch(24, 24, |t, v| {
        let tangent = point(t + 0.001, v) - point(t - 0.001, v);
        let around = point(t, v + 0.001) - point(t, v - 0.001);
        let (_, height, width) = section(t);
        skin.v(
            point(t, v),
            tangent.cross(around).unit(),
            t,
            v,
            width.min(height),
        )
    });
}

fn carapace(mesh: &mut Mesh, shell: Skin) {
    const BODY: usize = 112;
    const SIDES: usize = 32;
    const DOME: usize = 5;
    const LENGTH: f32 = 0.018;
    let cols = BODY + DOME - 1;
    let rim = shell_point(1., 0.);
    let center = V(rim.0, rim.1, 0.);
    let point = |u: f32, v: f32| {
        if u <= 1. {
            return shell_point(u, v);
        }
        // Continue along the slope of the final shell segment, then round
        // the cross section down to a single point below the rostrum.
        let (sn, cs) = ((u - 1.) * 0.87 / LENGTH).sin_cos();
        let edge = shell_point(1., v);
        let previous = shell_point(1. - 1. / (PROFILE.len() - 1) as f32, v);
        let slope = (edge - previous) / (edge.0 - previous.0);
        let dx = LENGTH * sn;
        center + V(dx, 0., 0.) + (edge - center + V(0., slope.1, slope.2) * dx) * cs
    };
    let first = mesh.vertices.len() as u32;
    mesh.patch(cols, SIDES, |along, v| {
        let col = (along * cols as f32).round() as usize;
        let u = if col <= BODY {
            col as f32 / BODY as f32
        } else {
            let angle = (col - BODY) as f32 / DOME as f32 * PI * 0.5;
            1. + angle * LENGTH / 0.87
        };
        let dx = point(u + 0.0005, v) - point(u - 0.0005, v);
        let ring = point(u, v + 0.001) - point(u, v - 0.001);
        let p = point(u, v);
        shell.v(p, dx.cross(ring).unit(), (p.0 + 0.49) / 0.87, v, 0.)
    });
    let tip = mesh.vertices.len() as u32;
    mesh.vertices.push(shell.v(
        center + V(LENGTH, 0., 0.),
        V(1., 0., 0.),
        1. + LENGTH / 0.87,
        0.,
        0.,
    ));
    // Reuse the last ring's indices; every face at the tip has finite area.
    for j in 0..SIDES as u32 {
        let edge = first + cols as u32 + j * (cols + 1) as u32;
        mesh.indices
            .extend_from_slice(&[edge, tip, edge + (cols + 1) as u32]);
    }
}

pub fn build_shells(mesh: &mut Mesh, first: usize) {
    for (i, patch) in PATCHES.iter().enumerate() {
        let shell = Skin {
            mat: SHELL,
            animal: (first + i) as i16,
            tint: V(patch.scale, (2 * i) as f32, 1.),
        };
        carapace(mesh, shell);
        // Flatten the rostrum laterally into a thin blade. Its base sinks into
        // the carapace and the narrow tip stays readable against the water.
        head_cuticle(
            mesh,
            Skin {
                mat: ROSTRUM,
                ..shell
            },
            |t| {
                let center = V(
                    0.259 + 0.226 * t,
                    0.282 - 0.004 * t + 0.002 * (t * PI).sin(),
                    0.,
                );
                let taper = (1. - t).powf(1.12);
                (
                    center,
                    0.002 + 0.039 * taper,
                    0.0012 + 0.029 * taper * taper,
                )
            },
        );
        for side in [-1., 1.] {
            let root = V(0.256, 0.256, side * 0.049);
            let eye = V(EYE.0, EYE.1, side * EYE.2);
            head_cuticle(
                mesh,
                Skin {
                    mat: EYESTALK,
                    ..shell
                },
                |t| {
                    let center = root.lerp(eye, t) + V::UP * (0.003 * (PI * t).sin());
                    let radius = 0.022 - 0.008 * t + 0.0018 * (PI * t).sin();
                    (center, radius, radius * 0.94)
                },
            );
        }
    }
}

fn claw_slot(index: usize, side: f32, pair: usize) -> f32 {
    (index * 4 + if side < 0. { 0 } else { 2 } + pair) as f32
}

pub fn build_appendages(mesh: &mut Mesh, first: usize) {
    for index in 0..COUNT {
        let skin = |mat, tint| Skin {
            mat,
            animal: (first + index) as i16,
            tint,
        };
        for side in [-1., 1.] {
            let point = |x, y, z| V(x, y, z * side);
            for short in [false, true] {
                let (reach, rise) = if short { (0.43, 0.12) } else { (0.89, 0.25) };
                let nodes: Vec<_> = (0..=14)
                    .map(|i| {
                        let t = i as f32 / 14.;
                        (
                            point(
                                0.348 + reach * t,
                                0.237 + rise * (PI * 0.85 * t).sin() - 0.044 * t,
                                0.041 + t * if short { 0.14 } else { 0.30 },
                            ),
                            0.0046 * (1. - 0.74 * t),
                        )
                    })
                    .collect();
                filament(
                    mesh,
                    skin(FEELER, V(0.80, 0.76, 0.59)),
                    &nodes,
                    side * 0.75 + rise,
                );
            }
            // Three pairs of walking legs and two smaller, brush-tipped feeding pairs.
            for j in 0..3 {
                let leg = j + if side < 0. { 0 } else { 3 };
                let slot = index * gait::LEGS + leg;
                // Ring coordinates and radius. The IK chain supplies world-space
                // centres and tangents while the animal moves.
                mesh.patch(8, gait::JOINTS - 1, |u, v| {
                    let joint = (v * (gait::JOINTS - 1) as f32).round() as usize;
                    let (sn, cs) = (TAU * u).sin_cos();
                    let radius = [0.011, 0.010, 0.006, 0.003][joint];
                    skin(WALKING_LEG, V(0.76, 0.69, 0.50)).v(
                        V(cs, sn, 0.),
                        V::UP,
                        slot as f32,
                        joint as f32,
                        radius,
                    )
                });
            }
            for pair in 0..2 {
                let slot = claw_slot(index, side, pair);
                let claw = skin(FEEDING_LEG, V(0.86, 0.77, 0.57));
                // A common wrist branches into two fine movable fingers.
                for (start, end, finger) in [(0, 3, 0.), (3, 4, -1.), (3, 4, 1.)] {
                    mesh.patch(7, end - start, |u, v| {
                        let joint = start + (v * (end - start) as f32).round() as usize;
                        let (sn, cs) = (TAU * u).sin_cos();
                        let radius = [0.011, 0.010, 0.009, 0.008, 0.0035][joint];
                        let mut vert = claw.v(V(cs, sn, 0.), V::UP, slot, joint as f32, radius);
                        vert.jaw_gill[0] = finger;
                        vert
                    });
                }
            }
        }
    }
}

pub fn build(mesh: &mut Mesh, first: usize) {
    for i in 0..COUNT {
        model(mesh, first + i, i);
    }
}

// Both rami grow from a short stalk. The blade broadens before tapering
// into a setal fringe, whose optical coverage is evaluated by Metal.
pub fn build_pleopods(mesh: &mut Mesh, first: usize) {
    for i in 0..COUNT {
        for side in [-1., 1.] {
            for pair in 0..5 {
                let root = shell_point(
                    0.18 + pair as f32 * 0.071,
                    if side > 0. { 0.90 } else { 0.60 },
                );
                let skin = Skin {
                    mat: SWIMMERET,
                    animal: (first + i) as i16,
                    tint: V(pair as f32, root.2, 0.),
                };
                for inner in [false, true] {
                    let point = |u: f32, t: f32| {
                        // The outer ramus includes the stalk; both surfaces meet at its tip.
                        let stalk = if inner { 1. } else { (t / 0.24).min(1.) };
                        let v = if inner {
                            t
                        } else {
                            ((t - 0.24) / 0.76).max(0.)
                        };
                        let len = if inner { 0.78 } else { 1. };
                        let width = if !inner && t < 0.24 {
                            0.0045
                        } else {
                            (0.0045 * (1. - v) + 0.025 * (PI * v).sin().max(0.).powf(0.72)) * len
                        };
                        let w = (2. * u - 1.) * width;
                        root + V(
                            -0.025 * stalk - 0.109 * v * len + w * 0.47,
                            -0.032 * stalk - 0.054 * v * len - w * 0.68 + 0.016 * v * v,
                            side * (0.008 * stalk
                                + if inner { -0.016 * v } else { 0.028 * v }
                                + w * 0.56),
                        )
                    };
                    mesh.patch(6, 16, |u, t| {
                        let normal = (point(u + 0.001, t) - point(u - 0.001, t))
                            .cross(point(u, (t + 0.001).min(1.)) - point(u, (t - 0.001).max(0.)))
                            .unit();
                        let mut vertex = skin.v(
                            point(u, t),
                            normal,
                            u,
                            t,
                            if inner { 0.24 + 0.76 * t } else { t },
                        );
                        vertex.jaw_gill = [root.0, root.1];
                        vertex
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod anatomy_tests {
    use super::*;

    #[test]
    fn mouth_end_has_no_open_edges() {
        use std::collections::HashMap;
        let mut mesh = Mesh::default();
        carapace(&mut mesh, Skin::new(SHELL, V(1., 1., 1.)));
        let rim_x = shell_point(1., 0.).0;
        let key = |p: V| [p.0.to_bits(), p.1.to_bits(), p.2.to_bits()];
        let mut edges = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let points = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].p);
            if points.iter().any(|p| p.0 > rim_x) {
                let normal = (points[1] - points[0]).cross(points[2] - points[0]);
                assert!(normal.0 > 0., "collapsed or inward-facing mouth triangle");
            }
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                if points[a].0 >= rim_x && points[b].0 >= rim_x {
                    // The two sides of the texture seam share positions.
                    let a = key(points[a]);
                    let b = key(points[b]);
                    let directions = edges.entry((a.min(b), a.max(b))).or_insert([0, 0]);
                    directions[usize::from(a > b)] += 1;
                }
            }
        }
        assert!(!edges.is_empty());
        assert!(edges.values().all(|&d| d == [1, 1]));
    }

    #[test]
    fn digestive_tissue_fits_inside_each_articulated_shell() {
        let mut mesh = Mesh::default();
        build(&mut mesh, 0);
        for i in 0..COUNT {
            let mut ends = (f32::MAX, f32::MIN);
            for v in mesh
                .vertices
                .iter()
                .filter(|v| v.material == VISCERA as f32 && v.animal == i as f32)
            {
                let u = (v.p.0 + 0.49) / 0.87;
                assert!((0. ..1.).contains(&u));
                let mid = shell_point(u, 0.);
                let height = shell_point(u, 0.25).1 - mid.1;
                let section = ((v.p.1 - mid.1) / height).powi(2) + (v.p.2 / mid.2).powi(2);
                assert!(section < 0.95, "tissue outside shell at {:?}", v.p);
                ends = (ends.0.min(u), ends.1.max(u));
            }
            assert!(ends.0 < 0.05 && ends.1 > 0.88);
        }
    }
}
