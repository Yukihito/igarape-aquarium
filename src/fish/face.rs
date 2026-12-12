//! The eye and the head use the same surface. This keeps the iris seated in
//! the cheek even at the oblique viewing angles encountered during a turn.
use super::{Pose, Species, flank};
use crate::{
    math::V,
    mesh::{Mesh, Skin, Vertex},
};
use std::f32::consts::TAU;

const LIP_INSET: f32 = 0.043;
const NECK: f32 = 0.64;
const MOUTH_HINGE: f32 = 0.854;

fn cover_edge(s: f32) -> f32 {
    0.675 - 0.025 * s + 0.116 * s * s
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Head {
    height: f32,
    width: f32,
    lip_y: f32,
    shortening: f32,
    muzzle_compression: f32,
    cornea_height: f32,
    eye_station: f32,
    eye_radius: f32,
}

impl Head {
    fn for_species(kind: Species) -> Self {
        match kind {
            Species::Cardinal => Self {
                height: 0.107,
                width: 0.082,
                lip_y: 0.015,
                shortening: 0.064,
                muzzle_compression: 0.32,
                cornea_height: 0.004,
                eye_station: 0.836,
                eye_radius: 0.043,
            },
            Species::Rummy => Self {
                height: 0.104,
                width: 0.078,
                lip_y: 0.006,
                shortening: 0.052,
                muzzle_compression: 0.30,
                cornea_height: 0.003875,
                eye_station: 0.820,
                eye_radius: 0.042,
            },
            Species::Angel => Self {
                height: 0.282,
                width: 0.124,
                lip_y: 0.025,
                shortening: 0.006,
                muzzle_compression: 0.,
                cornea_height: 0.005625,
                eye_station: 0.835,
                eye_radius: 0.045,
            },
        }
    }

    fn section(&self, kind: Species, u: f32) -> (f32, f32, f32) {
        let (old_h, old_w, old_mid) = flank(u, kind);
        let t = ((u - NECK) / (1. - NECK)).clamp(0., 1.);
        let dome = (1. - t * t * t).max(0.).sqrt();
        let mix = smooth(NECK, 0.78, u);
        let h = self.height * dome * (1. - 0.39 * t);
        let w = self.width * dome * (1. - 0.34 * t);
        let mid = self.lip_y + (1. - t) * (0.02 - self.lip_y);
        (
            old_h + (h - old_h) * mix,
            old_w + (w - old_w) * mix,
            old_mid + (mid - old_mid) * mix,
        )
    }

    fn mouth_distance(&self, u: f32, y: f32) -> f32 {
        let corner_drop = self.height * 0.14 * (1. - smooth(0.887, 1., u));
        y - self.lip_y + corner_drop
    }

    // The terminal lips meet across the front of the rounded snout. The same
    // signed distance drives their geometry and pigmentation in the shader.
    fn point(&self, kind: Species, u: f32, s: f32, c: f32, eye: V) -> V {
        let (h, w, mid) = self.section(kind, u);
        let y = mid + h * s;
        let distance = self.mouth_distance(u, y);
        let slit = (-((distance / (self.height * 0.050)).powi(2))).exp();
        let lip = slit
            * if kind == Species::Angel {
                smooth(0.885, 0.968, u)
            } else {
                smooth(0.854, 0.940, u)
            };
        let x = self.axis(u) - self.width * LIP_INSET * lip;
        // x increases toward the snout. Both ends sweep forward of the
        // trailing edge at mid-height. Keep the pigment on this same ridge.
        let cover = cover_edge(s);
        let fold = (-((u - cover) / 0.013).powi(2)).exp() * (1. - s * s);
        let [dx, dy] = self.eye_uv(x, y, eye);
        let r2 = dx * dx + dy * dy;
        let cornea = self.cornea_height * (1. - r2).max(0.).powi(2);
        V(x, y, (w * (1. + 0.021 * fold - 0.022 * lip) + cornea) * c)
    }

    fn normal(&self, kind: Species, u: f32, angle: f32, eye: V) -> V {
        let u = u.clamp(0.0002, 0.9998);
        let p = |u: f32, a: f32| self.point(kind, u, a.sin(), a.cos(), eye);
        (p(u + 0.0001, angle) - p(u - 0.0001, angle))
            .cross(p(u, angle + 0.001) - p(u, angle - 0.001))
            .unit()
    }

    fn axis(&self, u: f32) -> f32 {
        // Compress the rings ahead of the eye progressively, retaining their
        // width and height. This rounds the muzzle in plan and in profile.
        const MUZZLE: f32 = 0.825;
        let ahead = (u - MUZZLE).max(0.);
        u - 0.51
            - self.shortening * smooth(NECK, 1., u)
            - self.muzzle_compression * ahead * ahead / (1. - MUZZLE)
    }

    fn eye_uv(&self, x: f32, y: f32, center: V) -> [f32; 2] {
        [
            (x - center.0) / self.eye_radius,
            (y - center.1) / (0.95 * self.eye_radius),
        ]
    }
}

impl Species {
    // Centre of the split at the terminal ring. The lip weights are +0.15
    // and -0.85; water.metal advances each edge by 0.23 * abs(excursion).
    pub(super) fn lips(self, centre: V, yaw: f32, pitch: f32, scale: f32, jaw: f32) -> V {
        let head = Head::for_species(self);
        let x = head.axis(1.) - LIP_INSET * head.width + 0.115 * jaw;
        let y = head.lip_y - 0.35 * jaw;
        let (s, c) = yaw.sin_cos();
        let (up, flat) = pitch.sin_cos();
        let horizontal = x * flat - y * up;
        centre + V(horizontal * c, x * up + y * flat, horizontal * s) * scale
    }

    // Phase 0..1 is the approach, 1..2 the swallow. The operculum
    // follows the jaw with a slight lag before respiration takes over.
    pub(crate) fn feed_pose(self, fish: &mut Pose, phase: f32) {
        let gape = if self == Species::Angel { 0.076 } else { 0.052 };
        let jaw = smooth(0., 0.76, phase) * (1. - smooth(0.84, 1.48, phase));
        let gill = smooth(0.52, 1.19, phase) * (1. - smooth(1.19, 2., phase));
        fish.breathing[0] += (gape - fish.breathing[0]) * jaw;
        fish.breathing[1] += (0.31 * gape - fish.breathing[1]) * gill;
    }

    pub(crate) fn draw_in(self, fish: &Pose, grain: &mut Pose, blend: f32) {
        let [x, y, z, scale] = fish.center;
        let [yaw, pitch, ..] = fish.attitude;
        let lips = self.lips(V(x, y, z), yaw, pitch, scale, fish.breathing[0]);
        let [gx, gy, gz, r] = grain.center;
        // Draw the near edge to the open mouth before occluding the morsel.
        let (s, c) = yaw.sin_cos();
        let (up, flat) = pitch.sin_cos();
        let forward = V(c * flat, up, s * flat);
        let remaining = smooth(1., 0.70, blend);
        let at_lips = lips + forward * (0.66 * r * remaining - 0.012 * scale * (1. - remaining));
        let p = V(gx, gy, gz).lerp(at_lips, smooth(0., 0.76, blend));
        grain.center = [p.0, p.1, p.2, r * remaining];
    }
}

pub(super) fn body_and_eyes(mesh: &mut Mesh, kind: Species, skin: Skin) {
    let head = Head::for_species(kind);
    let (h, _, mid) = head.section(kind, head.eye_station);
    let eye = V(head.axis(head.eye_station), mid + h * 0.29, 0.);
    let surface = |u: f32, angle: f32, jaw: f32, gill: f32| {
        let (s, c) = angle.sin_cos();
        let p = head.point(kind, u, s, c, eye);
        let [dx, dy] = head.eye_uv(p.0, p.1, eye);
        let skin = Skin {
            tint: V(skin.tint.0, dx, dy),
            ..skin
        };
        let mut v = skin.v(
            p,
            head.normal(kind, u, angle, eye),
            u,
            0.5 + 0.5 * s,
            head.mouth_distance(u, p.1),
        );
        v.jaw_gill = [jaw, gill];
        v
    };
    // A split along the curved opercular margin lets the plate lift away
    // from the trunk. Its anterior hinge and the region around the eye stay put.
    mesh.patch(24, 40, |t, v| surface(NECK * t, TAU * v, 0., 0.));
    if kind == Species::Rummy {
        // Close the thickened peduncle around the transparent tail. Match
        // the terminal ring exactly and keep the midline centred on the fin.
        mesh.patch(4, 40, |t, v| {
            let mut end = surface(0., TAU * v, 0., 0.);
            let (along, radius) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
            end.p.0 -= 0.018 * along;
            end.p.1 *= radius;
            end.p.2 *= radius;
            end.n = (end.n * radius - V(along, 0., 0.)).unit();
            end
        });
    }
    for plate in [false, true] {
        mesh.patch(if plate { 26 } else { 12 }, 40, |t, v| {
            let angle = TAU * v;
            let (s, c) = angle.sin_cos();
            let edge = cover_edge(s);
            let (u, weight) = if plate {
                let u = edge + (MOUTH_HINGE - edge) * t;
                let weight = c * c.abs() * (1. - smooth(edge, edge + 0.075, u));
                (u, weight)
            } else {
                (NECK + (edge - NECK) * t, 0.)
            };
            surface(u, angle, 0., weight)
        });
    }
    // The recessed tissue spans the two edges only when the plate is open.
    mesh.patch(2, 40, |t, v| {
        let angle = TAU * v;
        let c = angle.cos();
        let edge = surface(cover_edge(angle.sin()), angle, 0., t * c * c.abs());
        lining(edge, t)
    });

    let lip_station = |t: f32| MOUTH_HINGE + (1. - MOUTH_HINGE) * t * (2. - t);
    let lip_angle = |u: f32| {
        let (h, _, mid) = head.section(kind, u);
        smooth(MOUTH_HINGE, 0.88, u)
            * (-head.mouth_distance(u, mid) / h.max(1e-6))
                .clamp(-1., 1.)
                .asin()
    };
    let jaw_weight =
        |u: f32, upper: bool| smooth(MOUTH_HINGE, 1., u) * if upper { 0.15 } else { -0.85 };
    // Upper and lower arcs meet exactly at the unposed lip line on both sides.
    // Lowering the jaw opens the front silhouette and exposes the mouth lining.
    for upper in [true, false] {
        mesh.patch(32, 20, |t, v| {
            let u = lip_station(t);
            let a = lip_angle(u);
            let opposite = std::f32::consts::PI - a;
            let angle = if upper {
                a + (opposite - a) * v
            } else {
                opposite + (TAU + a - opposite) * v
            };
            surface(u, angle, jaw_weight(u, upper), 0.)
        });
    }
    for far_side in [false, true] {
        mesh.patch(32, 4, |t, depth| {
            let u = lip_station(t);
            let a = lip_angle(u);
            let angle = if far_side {
                std::f32::consts::PI - a
            } else {
                a
            };
            let jaw = jaw_weight(u, false) + (jaw_weight(u, true) - jaw_weight(u, false)) * depth;
            let mut v = surface(u, angle, jaw, 0.);
            // Bow the interior inward. Both sides meet on the centreline at
            // the nose, including when the jaw is fully open.
            let inset = 4. * depth * (1. - depth) * smooth(MOUTH_HINGE, 0.99, u);
            v.p.0 -= 0.009 * inset;
            v.p.2 *= 1. - 0.10 * inset;
            lining(v, depth)
        });
    }
}

fn lining(mut vertex: Vertex, depth: f32) -> Vertex {
    vertex.material = 9.;
    vertex.tint = V(0.31, 0.17, 0.14).lerp(V(0.13, 0.066, 0.061), 4. * depth * (1. - depth));
    vertex
}
