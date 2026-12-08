//! The eye and the head use the same surface. This keeps the iris seated in
//! the cheek even at the oblique viewing angles encountered during a turn.
use super::{Species, flank};
use crate::{
    math::V,
    mesh::{Mesh, Skin},
};
use std::f32::consts::TAU;

const NECK: f32 = 0.64;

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
        let x = self.axis(u) - self.width * 0.043 * lip;
        // x increases toward the snout. Both ends sweep forward of the
        // trailing edge at mid-height. Keep the pigment on this same ridge.
        let cover = 0.675 - 0.025 * s + 0.116 * s * s;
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

pub(super) fn body_and_eyes(mesh: &mut Mesh, kind: Species, skin: Skin) {
    let head = Head::for_species(kind);
    let (h, _, mid) = head.section(kind, head.eye_station);
    let eye = V(head.axis(head.eye_station), mid + h * 0.29, 0.);
    // Preserve the original body spacing and concentrate rings on the head.
    for (count, front) in [(24, false), (50, true)] {
        mesh.patch(count, 40, |along, around| {
            let u = if front {
                NECK + (1. - NECK) * along * (2. - along)
            } else {
                NECK * along
            };
            let angle = TAU * around;
            let (s, c) = angle.sin_cos();
            let p = head.point(kind, u, s, c, eye);
            let [dx, dy] = head.eye_uv(p.0, p.1, eye);
            // Fish pigments only use the first tint channel. The other two
            // carry continuous eye coordinates across the cheek triangles.
            let skin = Skin {
                tint: V(skin.tint.0, dx, dy),
                ..skin
            };
            skin.v(
                p,
                head.normal(kind, u, angle, eye),
                u,
                0.5 + 0.5 * s,
                head.mouth_distance(u, p.1),
            )
        });
    }
}
