//! Continuous skin from the flank to the snout. The only splits in the
//! surface are the free edges of the gill covers and the oral opening.
use super::{Pose, Species, flank};
use crate::{
    aquarium::angles::sin_cos,
    math::V,
    mesh::{Mesh, Skin, Vertex},
};
use std::f32::consts::TAU;

const NECK: f32 = 0.61;
const RING: usize = 48;
const UPPER: f32 = 0.15;
const LOWER: f32 = -0.85;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn ridge(d: f32) -> f32 {
    (-d * d).exp()
}

struct Head {
    kind: Species,
    tip: f32,
    lip_y: f32,
    hinge: f32,
    rim: f32,
    // Posterior margin of the operculum, horizontal eye diameter and
    // preorbital distance. The last two are fractions of head length.
    cover: f32,
    orbit: f32,
    snout: f32,
    eye_y: f32,
    eye_depth: f32,
}

impl Head {
    fn for_species(kind: Species) -> Self {
        match kind {
            Species::Cardinal => Self {
                kind,
                tip: 0.370,
                lip_y: 0.019,
                hinge: 0.937,
                rim: 0.006,
                cover: 0.642,
                orbit: 0.422,
                snout: 0.194,
                eye_y: 0.032,
                eye_depth: 0.059,
            },
            Species::Rummy => Self {
                kind,
                tip: 0.3855,
                lip_y: 0.012,
                hinge: 0.947,
                rim: 0.007,
                cover: 0.652,
                orbit: 0.353,
                snout: 0.298,
                eye_y: 0.028,
                eye_depth: 0.055,
            },
            Species::Angel => Self {
                kind,
                tip: 0.484,
                lip_y: 0.061,
                hinge: 0.958,
                rim: 0.012,
                cover: 0.638,
                orbit: 0.317,
                snout: 0.329,
                eye_y: 0.062,
                eye_depth: 0.085,
            },
        }
    }

    fn axis(&self, u: f32) -> f32 {
        // Keep the flank and fin roots fixed. Compress only the tetra head.
        let t = ((u - 0.66) / 0.34).max(0.);
        u - 0.51 - (0.49 - self.tip) * t * t * (2. - t)
    }

    fn eye(&self) -> (f32, f32) {
        let length = self.tip - self.axis(self.cover);
        let radius = 0.5 * length * self.orbit;
        let eye_x = self.tip - length * self.snout - radius;
        (eye_x, radius)
    }

    fn eye_uv(&self, x: f32, y: f32) -> [f32; 2] {
        let (eye_x, radius) = self.eye();
        [(x - eye_x) / radius, (y - self.eye_y) / (0.97 * radius)]
    }

    // The upper part of the rummy's cover lies against the skull.
    // Share its hinge with the lining to keep the dorsal scales closed.
    fn cover_lift(&self, s: f32, c: f32) -> f32 {
        let side = c * c.abs();
        if self.kind == Species::Rummy {
            side * (1. - smooth(0.09, 0.72, s))
        } else {
            side
        }
    }

    fn cover_edge(&self, s: f32) -> f32 {
        // The dorsal hinge is short. The lower branch sweeps under the cheek
        // towards the throat, especially on the deep-bodied cichlid.
        let (upper, lower) = match self.kind {
            Species::Cardinal => (0.064, 0.149),
            Species::Rummy => (0.080, 0.156),
            Species::Angel => (0.052, 0.182),
        };
        let t = s - 0.095;
        self.cover + t * t * if t > 0. { upper } else { lower }
    }

    fn section(&self, u: f32) -> (f32, f32, f32) {
        let (old_h, old_w, old_mid) = flank(u, self.kind);
        if u <= 0.655 {
            return (old_h, old_w, old_mid);
        }
        if u >= 1. {
            return (0., 0., self.lip_y);
        }
        let q = ((self.tip - self.axis(u)) / (self.tip - 0.145)).clamp(0., 1.);
        let root = q.sqrt();
        // The bony forehead recedes above a small projecting jaw. The
        // tetra skulls have much shallower profiles and a broader crown.
        let (h, w, mid) = match self.kind {
            Species::Cardinal => (
                root * (0.105 + 0.011 * q),
                root * (0.084 - 0.009 * q),
                0.005 * q,
            ),
            Species::Rummy => (
                root * (0.100 + 0.003 * q),
                root * (0.076 - 0.004 * q),
                0.012 * q,
            ),
            Species::Angel => {
                let brow = ridge((q - 0.20) / 0.13) * smooth(0., 0.10, q);
                (
                    root * (0.071 + 0.292 * root - 0.042 * q) - 0.010 * brow,
                    root * (0.096 + 0.037 * q),
                    -0.035 * q - 0.009 * brow,
                )
            }
        };
        let blend = smooth(0.655, 0.796, u);
        (
            old_h + (h - old_h) * blend,
            old_w + (w - old_w) * blend,
            old_mid + (self.lip_y + mid - old_mid) * blend,
        )
    }

    // Spread mandibular motion back under the cheek. Moving only the lip
    // rings stretches the chin into a vertical step at maximum gape.
    fn jaw_weight(&self, u: f32, s: f32, upper: bool) -> f32 {
        if upper {
            return UPPER * smooth(self.hinge, 1., u);
        }
        let joint = (self.hinge - 0.10 * smooth(0., 0.86, -s)).max(self.cover_edge(s) + 0.008);
        LOWER * smooth(joint, 1., u)
    }

    fn lip_roll(&self, d: f32) -> f32 {
        let seam = ridge(d / 0.46);
        let lower = ridge((d + 1.08) / 0.76);
        let upper = ridge((d - 1.10) / 0.82);
        let projection = match self.kind {
            Species::Cardinal => 0.29 * lower + 0.34 * upper,
            Species::Rummy => 0.76 * lower + 0.24 * upper,
            Species::Angel => 0.69 * lower + 0.42 * upper,
        };
        projection - 0.33 * seam - 0.16 * ridge((d - 2.3) / 0.66)
    }

    fn point(&self, u: f32, s: f32, c: f32) -> V {
        let (h, w, mid) = self.section(u);
        // Bend the equator into the commissure without dragging the crown
        // or chin with it. Both half rings meet here when the mouth closes.
        let lip = smooth(self.hinge, 1., u);
        // Keep the opening almost transverse even where the forehead rises
        // steeply. The recess beside the maxilla ends at the corner, not
        // at the back of the eye.
        let drop = match self.kind {
            Species::Cardinal => 0.55,
            Species::Rummy => 0.27,
            Species::Angel => 0.46,
        };
        let corner = self.lip_y - drop * self.rim * (1. - lip);
        let flatten = smooth(self.hinge - 0.085, self.hinge, u);
        let y = mid + h * s + (corner - mid) * flatten * c * c;
        let roll = lip * self.lip_roll(h * s / self.rim);
        let x = self.axis(u) + self.rim * roll;
        let [dx, dy] = self.eye_uv(x, y);
        let r = dx.hypot(dy);
        let g = u - self.cover_edge(s);
        let plate = 0.044 * ridge((g - 0.009) / 0.014) - 0.022 * ridge((g + 0.006) / 0.009);
        let cheek = 0.029 * ridge((g - 0.067 - 0.022 * s) / 0.021) * ridge((s + 0.28) / 0.52);
        let joint = match self.kind {
            Species::Cardinal => 1.58,
            Species::Rummy => 2.02,
            Species::Angel => 2.34,
        };
        let maxilla = ridge((dx - joint - 0.34 * dy) / 0.17) * ridge((dy + 0.47) / 0.43);
        let skin = w * (1. + (plate + cheek + 0.061 * maxilla) * c * c + 0.055 * roll);
        // The iris sits in a shallow inclined socket. Mapping the pupil
        // directly onto the tapering skull would wrap it around the nose.
        let socket = self.eye_depth * (1. - 0.19 * dx - 0.075 * dy);
        let lens = 0.13 * (1. - r * r).max(0.).powi(2);
        let rim = 0.034 * ridge((r - 1.06) / 0.11) - 0.026 * ridge((r - 0.94) / 0.09);
        let blend = (1. - smooth(0.76, 1.39, r)) * smooth(0., 0.65, c.abs());
        let z = skin * c
            + (socket + self.eye_depth * (lens + rim) - skin * c.abs()) * blend * c.signum();
        V(x, y, z)
    }

    fn normal(&self, u: f32, angle: f32) -> V {
        let u = u.clamp(0.0002, 0.9998);
        let p = |u: f32, a: f32| self.point(u, a.sin(), a.cos());
        ((p(u + 0.0001, angle) - p(u - 0.0001, angle)) * 5000.)
            .cross(p(u, angle + 0.001) - p(u, angle - 0.001))
            .unit()
    }
}

fn face_point(centre: V, yaw: f32, pitch: f32, scale: f32, x: f32, y: f32) -> V {
    let (s, c) = sin_cos(yaw);
    let (up, flat) = sin_cos(pitch);
    let horizontal = x * flat - y * up;
    centre + V(horizontal * c, x * up + y * flat, horizontal * s) * scale
}

impl Species {
    // Rotate the exposed eye about a point one radius below the apex
    // of the cornea (the lens term in Head::point peaks at 0.13).
    pub(super) fn eye_pivot(self) -> [f32; 2] {
        let head = Head::for_species(self);
        let (x, radius) = head.eye();
        [x, head.eye_depth * 1.13 - radius]
    }

    // Tracking uses the same landmarks as the mesh, including pitch.
    pub(crate) fn face_targets(self, pose: Pose) -> (V, V) {
        let head = Head::for_species(self);
        let [x, y, z, scale] = pose.center;
        let [yaw, pitch, ..] = pose.attitude;
        let center = V(x, y, z);
        let eye = face_point(center, yaw, pitch, scale, head.eye().0, head.eye_y);
        (eye, self.lips(center, yaw, pitch, scale, pose.breathing[0]))
    }

    // Midpoint between the projecting premaxilla and the descending
    // mandible. Match the two paths in the Metal pose transform.
    pub(super) fn lips(self, centre: V, yaw: f32, pitch: f32, scale: f32, jaw: f32) -> V {
        let head = Head::for_species(self);
        let x = head.tip + head.rim * head.lip_roll(0.) + 0.5 * (0.68 * UPPER + 0.07 * LOWER) * jaw;
        let y = head.lip_y + 0.5 * (UPPER + LOWER) * jaw;
        face_point(centre, yaw, pitch, scale, x, y)
    }

    pub(super) fn gape(self) -> f32 {
        match self {
            Species::Cardinal => 0.043,
            Species::Rummy => 0.041,
            Species::Angel => 0.061,
        }
    }

    // Phase 0..1 is the approach, 1..2 the swallow. The operculum
    // follows the jaw with a slight lag before respiration takes over.
    pub(crate) fn feed_pose(self, fish: &mut Pose, phase: f32) {
        let gape = self.gape();
        let jaw = smooth(0., 0.76, phase) * (1. - smooth(0.84, 1.48, phase));
        let gill = smooth(0.52, 1.19, phase) * (1. - smooth(1.19, 2., phase));
        fish.breathing[0] += (gape - fish.breathing[0]) * jaw;
        fish.breathing[1] += (0.31 * gape - fish.breathing[1]) * gill;
    }

    pub(crate) fn draw_chip(self, fish: &Pose, grain: &mut Pose, phase: f32) {
        let [x, y, z, scale] = fish.center;
        let [yaw, pitch, ..] = fish.attitude;
        let remaining = 1. - smooth(1.04, 1.52, phase);
        let r = scale * self.gape() * 0.72 * smooth(0.65, 1., phase) * remaining;
        let lips = self.lips(V(x, y, z), yaw, pitch, scale, fish.breathing[0]);
        let tip = face_point(lips, yaw, pitch, 1., r * 0.85 - 0.01 * (1. - remaining), 0.);
        let [gx, gy, gz, radius] = grain.center;
        // Only the detached chip follows the mouth. The core keeps
        // its simulated position, even at peak jaw opening.
        let edge = face_point(V(gx, gy, gz), yaw, pitch, 1., -0.48 * radius, 0.);
        let chip = edge.lerp(tip, smooth(0.72, 1.08, phase));
        grain.breathing = [chip.0, chip.1, chip.2, r];
    }

    pub(crate) fn draw_in(self, fish: &Pose, grain: &mut Pose, blend: f32) {
        let [x, y, z, scale] = fish.center;
        let [yaw, pitch, ..] = fish.attitude;
        let lips = self.lips(V(x, y, z), yaw, pitch, scale, fish.breathing[0]);
        let [gx, gy, gz, r] = grain.center;
        // Draw the near edge to the open mouth before occluding the morsel.
        let (s, c) = sin_cos(yaw);
        let (up, flat) = sin_cos(pitch);
        let forward = V(c * flat, up, s * flat);
        let remaining = smooth(1., if self == Species::Angel { 0.70 } else { 0.79 }, blend);
        let at_lips = lips + forward * (0.66 * r * remaining - 0.012 * scale * (1. - remaining));
        let pull = if self == Species::Angel {
            smooth(0., 0.76, blend)
        } else {
            smooth(0.74, 0.92, blend)
        };
        let p = V(gx, gy, gz).lerp(at_lips, pull);
        grain.center = [p.0, p.1, p.2, r * remaining];
    }
}

pub(super) fn body_and_eyes(mesh: &mut Mesh, kind: Species, skin: Skin) {
    let head = Head::for_species(kind);
    let surface = |u: f32, angle: f32, jaw: f32, gill: f32| {
        let (s, c) = angle.sin_cos();
        let p = head.point(u, s, c);
        let [dx, dy] = head.eye_uv(p.0, p.1);
        let skin = Skin {
            tint: V(skin.tint.0, dx, dy),
            ..skin
        };
        // Across the lips, use physical distance instead of pinching the
        // entire vertical pigment range into the last vertex.
        let latitude = if u > 0.86 {
            s * (head.section(u).0 / (6. * head.rim)).min(1.)
        } else {
            s
        };
        let mut v = skin.v(
            p,
            head.normal(u, angle),
            u,
            0.5 + 0.5 * latitude,
            u - head.cover_edge(s),
        );
        v.jaw_gill = [jaw, gill];
        v
    };
    // A split along the curved opercular margin lets the plate lift away
    // from the trunk. Its anterior hinge and the region around the eye stay put.
    mesh.patch(24, RING, |t, v| surface(NECK * t, TAU * v, 0., 0.));
    // Round off the peduncle inside the transparent tail, including the
    // lowered centre of the angelfish's terminal ring.
    let (_, _, mid) = flank(0., kind);
    mesh.patch(4, RING, |t, v| {
        let mut end = surface(0., TAU * v, 0., 0.);
        let (along, radius) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
        end.p.0 -= 0.018 * along;
        end.p.1 = mid + (end.p.1 - mid) * radius;
        end.p.2 *= radius;
        end.uv[1] = 0.5 + radius * (end.uv[1] - 0.5);
        end.n = (end.n * radius - V(along, 0., 0.)).unit();
        end
    });
    // Spend more angular samples on the orbit, lip folds and gill margin.
    // Ease into this spacing from the original circular neck ring.
    let concentrate = |angle: f32, weight: f32| angle - 0.235 * weight * (2. * angle).sin();
    for plate in [false, true] {
        mesh.patch(if plate { 46 } else { 12 }, RING, |t, v| {
            let angle = concentrate(TAU * v, if plate { 1. } else { t });
            let (s, c) = angle.sin_cos();
            let edge = head.cover_edge(s);
            let (u, weight) = if plate {
                let u = edge + (head.hinge - edge) * t;
                let weight = head.cover_lift(s, c) * (1. - smooth(edge, edge + 0.075, u));
                (u, weight)
            } else {
                (NECK + (edge - NECK) * t, 0.)
            };
            surface(u, angle, head.jaw_weight(u, s, s >= 0.), weight)
        });
    }
    // The recessed tissue spans the two edges only when the plate is open.
    mesh.patch(2, RING, |t, v| {
        let angle = concentrate(TAU * v, 1.);
        let (s, c) = angle.sin_cos();
        let edge = surface(head.cover_edge(s), angle, 0., t * head.cover_lift(s, c));
        lining(edge, t)
    });

    let lip_station = |t: f32| head.hinge + (1. - head.hinge) * t * (2. - t);
    // Upper and lower arcs meet exactly at the unposed lip line on both sides.
    // Lowering the jaw opens the front silhouette and exposes the mouth lining.
    for upper in [true, false] {
        mesh.patch(22, RING / 2, |t, v| {
            let u = lip_station(t);
            let angle = std::f32::consts::PI * if upper { v } else { 1. + v };
            let a = concentrate(angle, 1.);
            surface(u, a, head.jaw_weight(u, a.sin(), upper), 0.)
        });
    }
    for far_side in [false, true] {
        mesh.patch(22, 6, |t, depth| {
            let u = lip_station(t);
            let angle = if far_side { std::f32::consts::PI } else { 0. };
            let jaw =
                head.jaw_weight(u, 0., false) * (1. - depth) + head.jaw_weight(u, 0., true) * depth;
            let mut v = surface(u, angle, jaw, 0.);
            // Bow the interior inward. Both sides meet on the centreline at
            // the nose, including when the jaw is fully open.
            let inset = 4. * depth * (1. - depth) * smooth(head.hinge, 0.99, u);
            v.p.0 -= 1.65 * head.rim * inset;
            v.p.2 *= 1. - 0.24 * inset;
            lining(v, depth)
        });
    }
}

fn lining(mut vertex: Vertex, depth: f32) -> Vertex {
    vertex.material = 9.;
    vertex.uv[1] = depth;
    let inside = 4. * depth * (1. - depth);
    let rim = V(0.48, 0.33, 0.26);
    vertex.tint = rim.lerp(V(0.13, 0.066, 0.061), inside);
    vertex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tetra_depth_and_width_peak_separately_and_taper_into_the_tail() {
        for (kind, depth_range, width_range) in [
            (Species::Cardinal, 0.25..0.27, 0.16..0.18),
            (Species::Rummy, 0.23..0.25, 0.15..0.17),
        ] {
            let head = Head::for_species(kind);
            let length = head.tip - head.axis(0.);
            let mut deepest = (0., 0.);
            let mut widest = (0., 0.);
            for i in 0..=1000 {
                let u = i as f32 / 1000.;
                let (h, w, _) = head.section(u);
                if h > deepest.0 {
                    deepest = (h, u);
                }
                if w > widest.0 {
                    widest = (w, u);
                }
            }
            assert!(depth_range.contains(&(2. * deepest.0 / length)));
            assert!(width_range.contains(&(2. * widest.0 / length)));
            assert!(widest.1 > deepest.1);
            let (h, w, _) = head.section(0.08);
            assert!((0.08..0.12).contains(&(2. * h / length)));
            assert!(w < 0.3 * widest.0 && h < head.section(0.).0);
        }
    }

    #[test]
    fn orbit_and_snout_follow_species_landmarks() {
        for (kind, diameter, snout) in [
            (Species::Cardinal, 0.42, 0.19),
            (Species::Rummy, 0.35, 0.30),
            (Species::Angel, 0.32, 0.33),
        ] {
            let head = Head::for_species(kind);
            let mut mesh = Mesh::default();
            body_and_eyes(&mut mesh, kind, Skin::new(kind.material(), V::UP));
            let skin = mesh
                .vertices
                .iter()
                .filter(|v| v.material == kind.material() as f32);
            let tip = skin.clone().map(|v| v.p.0).fold(f32::MIN, f32::max);
            let edge = skin
                .clone()
                .filter(|v| v.jaw_gill[1] > 0.95)
                .map(|v| v.p.0)
                .fold(f32::MAX, f32::min);
            let length = tip - edge;
            let (eye, radius) = head.eye();
            assert!((2. * radius / length - diameter).abs() < 0.02);
            assert!(((tip - eye - radius) / length - snout).abs() < 0.025);
            for v in skin.filter(|v| v.tint.1.hypot(v.tint.2) < 1.) {
                assert_eq!(v.jaw_gill, [0., 0.]);
            }
        }
    }

    #[test]
    fn lining_meets_the_moving_rims_and_food_tracks_the_opening() {
        for kind in Species::ALL {
            let mut mesh = Mesh::default();
            body_and_eyes(&mut mesh, kind, Skin::new(kind.material(), V::UP));
            // A shared position and both matching weights keep each boundary
            // closed throughout a breath, including the peak feeding pose.
            for v in mesh.vertices.iter().filter(|v| v.material == 9.) {
                let margin = v.uv[1] == 0. || v.uv[1] == 1.;
                if margin {
                    assert!(mesh.vertices.iter().any(|w| w.material != 9.
                        && (w.p - v.p).len() < 1e-5
                        && (w.jaw_gill[0] - v.jaw_gill[0]).abs() < 1e-5
                        && (w.jaw_gill[1] - v.jaw_gill[1]).abs() < 1e-5));
                }
            }
            let mut pose = Pose {
                center: [0., 0., 0., 1.],
                ..Pose::default()
            };
            kind.feed_pose(&mut pose, 0.8);
            let lip = |upper: bool| {
                let v = mesh
                    .vertices
                    .iter()
                    .find(|v| v.material != 9. && v.uv[0] == 1. && (v.jaw_gill[0] > 0.) == upper)
                    .unwrap();
                let dy = pose.breathing[0] * v.jaw_gill[0];
                v.p + V(dy * if upper { 0.68 } else { 0.07 }, dy, 0.)
            };
            let (_, target) = kind.face_targets(pose);
            assert!((lip(true).lerp(lip(false), 0.5) - target).len() < 1e-5);
        }
    }
}
