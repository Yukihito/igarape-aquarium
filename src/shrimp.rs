//! Amano shrimp graze in separate patches of the open sand channel.
mod gait;
mod mouth;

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
const COMPOUND_EYE: u8 = 14;
const FEELER: u8 = 15;
const WALKING_LEG: u8 = 16;
const FEEDING_LEG: u8 = 17;
const SWIMMERET: u8 = 18;
const TAIL_FAN: u8 = 19;
const FOOD_FLAKE: u8 = 21;
pub(super) const MOUTH_CUTICLE: u8 = 25;
const VISCERA: u8 = 22;
pub(super) const EYESTALK: u8 = 23;
pub(super) const ANTENNAL_SCALE: u8 = 24;
const EYE: V = V(0.325, 0.282, 0.056);
const TAIL_X: f32 = -0.525;
const BODY_LENGTH: f32 = 0.905;

// Centre height, vertical radius and half-width, from the tail to the face.
// The abdomen has a shallow crest behind the carapace. Its last segment
// carries its depth almost to the fan, while the face narrows below the eyes.
const PROFILE: [V; 12] = [
    V(0.148, 0.020, 0.020),
    V(0.162, 0.037, 0.033),
    V(0.177, 0.045, 0.042),
    V(0.198, 0.057, 0.053),
    V(0.222, 0.071, 0.063),
    V(0.237, 0.084, 0.073),
    V(0.235, 0.082, 0.078),
    V(0.227, 0.082, 0.083),
    V(0.232, 0.083, 0.081),
    V(0.240, 0.074, 0.073),
    V(0.248, 0.054, 0.055),
    V(0.266, 0.022, 0.013),
];

// Follow each curved plate edge around the shell. The second abdominal
// pleuron is broader on the flank, overlapping its two neighbours.
fn abdominal_plate(u: f32, sin: f32) -> (f32, f32) {
    let flank = 1. - sin * sin;
    let sweep = flank * (0.75 - 0.25 * sin);
    let mut last = 0.;
    for (back, bow) in [
        (0.132, 0.012),
        (0.219, 0.018),
        (0.309, 0.023),
        (0.407, 0.039),
        (0.510, -0.008),
        (0.606, 0.027),
    ] {
        let end = back - bow * sweep;
        if u <= end {
            let phase = ((u - last) / (end - last)).clamp(0., 1.);
            let distance = (u - last).min(end - u);
            let seam = (1. - distance / 0.013).clamp(0., 1.);
            return (seam * seam, (PI * phase).sin().max(0.));
        }
        last = end;
    }
    let seam = (1. - (u - last) / 0.014).clamp(0., 1.);
    (seam * seam, 0.)
}

fn shell_point(u: f32, v: f32) -> V {
    let u = u.clamp(0., 1.);
    let index = u * (PROFILE.len() - 1) as f32;
    let i = (index as usize).min(PROFILE.len() - 2);
    let t = index - i as f32;
    let a = PROFILE[i];
    let b = PROFILE[i + 1];
    // Hermite interpolation keeps the dorsal line smooth across stations.
    let m0 = if i == 0 {
        b - a
    } else {
        (b - PROFILE[i - 1]) * 0.5
    };
    let m1 = if i + 2 == PROFILE.len() {
        b - a
    } else {
        (PROFILE[i + 2] - a) * 0.5
    };
    let V(y, h, w) = a.lerp(b, t * t * (3. - 2. * t)) + (m0 * (1. - t) - m1 * t) * (t * (1. - t));
    let (sn, cs) = (v.rem_euclid(1.) * TAU).sin_cos();
    let (seam, lobe) = abdominal_plate(u, sn);
    let ventral = (-sn).max(0.);
    let height = y + h * sn - h * 0.15 * ventral * lobe;
    let width = w * cs * (1. + 0.19 * sn * sn + 0.08 * ventral * lobe);
    V(
        TAIL_X + BODY_LENGTH * u,
        y + (height - y) * (1. - 0.028 * seam),
        width * (1. - 0.08 * seam),
    )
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

fn tail_fan(mesh: &mut Mesh, skin: Skin, index: usize) {
    for lane in -2_i32..=2 {
        // A narrow central telson lies above paired inner and outer uropods.
        // The broad outer blades have rounded tips and a raised outer rib.
        let (reach, spread, breadth, level) = match lane.abs() {
            0 => (0.148, 0., 0.017, 0.009),
            1 => (0.168, 0.040, 0.024, 0.004),
            _ => (0.159, 0.077, 0.032, 0.),
        };
        let point = |u: f32, t: f32| {
            let t = t.clamp(0., 1.);
            let across = 2. * u - 1.;
            let width = breadth * ((PI * t).sin().max(0.).powf(0.64) + 0.12 * (1. - t) + 0.07 * t);
            let lateral = lane.signum() as f32 * across;
            let keel = (1. - (lateral - 0.55).abs() * 2.).max(0.);
            let ridge = if lane.abs() == 2 {
                0.004 * keel * (PI * t).sin()
            } else {
                0.
            };
            let z = lane.signum() as f32 * spread * (0.16 + 0.84 * t) + across * width;
            V(
                -0.482 - reach * t,
                0.148 - 0.050 * t + level + ridge + 0.006 * (PI * t).sin()
                    - 0.16 * (across * width).abs(),
                z,
            )
        };
        mesh.patch(10, 20, |u, t| {
            let normal = (point(u, (t + 0.001).min(1.)) - point(u, (t - 0.001).max(0.)))
                .cross(point(u + 0.001, t) - point(u - 0.001, t))
                .unit();
            skin.v(point(u, t), normal, u, t, index as f32)
        });
    }
}

fn model(mesh: &mut Mesh, id: usize, index: usize) {
    let skin = |mat, tint| Skin {
        mat,
        animal: id as i16,
        tint,
    };
    tail_fan(mesh, skin(TAIL_FAN, V(0.57, 0.58, 0.46)), index);

    // The stomach sits above and forward of paired lobes of the digestive gland.
    // Keep these volumes inside the shell so their silhouettes shift in parallax.
    let organ = |tint| skin(VISCERA, tint);
    let olive = V(0.47, 0.41 + 0.012 * index as f32, 0.235);
    mesh.ellipsoid(
        V(0.227, 0.259, 0.),
        V(0.064, 0.029, 0.034),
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
                    side * 0.84 * (center.2 + radii.2 * (cs * lobed + 0.18 * (t * PI).sin())),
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
    mesh.ellipsoid(
        V(0.254, 0.196, 0.),
        V(0.023, 0.012, 0.019),
        skin(mouth::LIP, V(0.42, 0.35, 0.23)),
        18,
    );
    for side in [-1., 1.] {
        let point = |x, y, z| V(x, y, z * side);
        let eye = point(EYE.0, EYE.1, EYE.2);
        mesh.ellipsoid(
            eye,
            V(0.018, 0.018, 0.019),
            skin(COMPOUND_EYE, V(0.112, 0.087, 0.064)),
            24,
        );
        for pair in 0..2 {
            let slot = claw_slot(index, side, pair);
            // One morsel follows the brush, the oral combs and finally the jaws.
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
    const BODY: usize = 160;
    const SIDES: usize = 32;
    const BLADE: usize = 16;
    const LENGTH: f32 = 0.08;
    const TIP_Y: f32 = 0.282;
    let cols = BODY + BLADE - 1;
    let rim = shell_point(1., 0.);
    let tip_position = V(rim.0 + LENGTH, TIP_Y, 0.);
    let point = |u: f32, v: f32| {
        if u <= 1. {
            return shell_point(u, v);
        }
        // The carapace narrows between the eyes into a laterally flattened
        // rostrum. Continue the same rings so the root has no internal wall.
        let t = ((u - 1.) * BODY_LENGTH / LENGTH).clamp(0., 1.);
        let edge = shell_point(1., v);
        V(
            rim.0 + LENGTH * t,
            TIP_Y + (edge.1 - TIP_Y) * (1. - t) * (-0.65 * t).exp(),
            edge.2 * (1. - t) * (-2.4 * t).exp(),
        )
    };
    let first = mesh.vertices.len() as u32;
    mesh.patch(cols, SIDES, |along, v| {
        let col = (along * cols as f32).round() as usize;
        let u = if col <= BODY {
            col as f32 / BODY as f32
        } else {
            1. + (col - BODY) as f32 / BLADE as f32 * LENGTH / BODY_LENGTH
        };
        let dx = point(u + 0.0005, v) - point(u - 0.0005, v);
        let ring = point(u, v + 0.001) - point(u, v - 0.001);
        let p = point(u, v);
        let (seam, _) = abdominal_plate(u, (v * TAU).sin());
        shell.v(
            p,
            dx.cross(ring).unit(),
            (p.0 - TAIL_X) / BODY_LENGTH,
            v,
            seam,
        )
    });
    let tip = mesh.vertices.len() as u32;
    mesh.vertices.push(shell.v(
        tip_position,
        V(1., 0., 0.),
        1. + LENGTH / BODY_LENGTH,
        0.,
        0.,
    ));
    let rear = mesh.vertices.len() as u32;
    mesh.vertices.push(shell.v(
        V(TAIL_X - 0.008, PROFILE[0].0, 0.),
        V(-1., 0., 0.),
        0.,
        0.,
        0.,
    ));
    for j in 0..SIDES as u32 {
        let edge = first + j * (cols + 1) as u32;
        mesh.indices
            .extend_from_slice(&[edge, edge + (cols + 1) as u32, rear]);
    }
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
            tint: V(patch.scale, i as f32, 1.),
        };
        carapace(mesh, shell);
        for side in [-1., 1.] {
            // Flattened antennal scale beside the base of each flagellum.
            head_cuticle(
                mesh,
                Skin {
                    mat: ANTENNAL_SCALE,
                    ..shell
                },
                |t| {
                    let center = V(
                        0.310 + 0.125 * t,
                        0.248 + 0.017 * t,
                        side * (0.032 + 0.029 * t),
                    );
                    let blade = (PI * t).sin().max(0.).powf(0.8);
                    (center, 0.001 + 0.004 * blade, 0.001 + 0.015 * blade)
                },
            );
            let root = V(0.269, 0.263, side * 0.036);
            let eye = V(EYE.0, EYE.1, side * EYE.2);
            head_cuticle(
                mesh,
                Skin {
                    mat: EYESTALK,
                    ..shell
                },
                |t| {
                    let center = root.lerp(eye, t) + V::UP * (0.003 * (PI * t).sin());
                    let radius = 0.015 - 0.004 * t + 0.0014 * (PI * t).sin();
                    (center, radius, radius * 0.94)
                },
            );
        }
    }
}

// UV and tint store discrete indices on these materials. Validate once when
// the static mesh is built, before any pass can dereference the rig buffer.
pub fn valid_indices(v: &crate::mesh::Vertex, first: usize) -> bool {
    let index = |x: f32, len: usize| (0.0..len as f32).contains(&x) && x.fract() == 0.;
    let owner = v.animal - first as f32;
    let belongs = |per: usize| index(owner, COUNT) && index(v.uv[0] - owner * per as f32, per);
    match v.material as u8 {
        WALKING_LEG => belongs(gait::LEGS) && index(v.uv[1], gait::JOINTS),
        FEEDING_LEG => belongs(4) && index(v.uv[1], 5),
        FOOD_FLAKE => belongs(4) && v.uv[1] == 5.,
        MOUTH_CUTICLE => index(owner, COUNT) && v.tint.0 == owner && index(v.tint.2, 5),
        SHELL => index(owner, COUNT) && v.tint.1 == owner,
        _ => true,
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
            mouth::appendages(mesh, (first + index) as i16, index, side);
            for short in [false, true] {
                let (reach, rise) = if short { (0.43, 0.12) } else { (0.89, 0.25) };
                let nodes: Vec<_> = (0..=14)
                    .map(|i| {
                        let t = i as f32 / 14.;
                        (
                            point(
                                0.334 + reach * t,
                                0.249 + rise * (PI * 0.85 * t).sin() - 0.044 * t,
                                0.030 + t * if short { 0.14 } else { 0.30 },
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
                    if finger != 0. {
                        mouth::claw_brush(mesh, claw, slot, finger);
                    }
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
        assert!(
            mesh.vertices.iter().any(|v| v.p.0 > rim_x + 0.07),
            "rostrum must extend from the closed shell"
        );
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
                let u = (v.p.0 - TAIL_X) / BODY_LENGTH;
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
