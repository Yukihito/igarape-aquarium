// Daley & Edgecombe (2014), figs. 10–11, and Moysiuk & Caron (2019),
// supplementary fig. 8. Relief and fit around the appendages are inferred.
use super::{Mesh, Skin, TAU, V, cuticle, part};

const SIDES: usize = 80;
// Radius in the unfolded shield and elevation in mm. The lip rises
// just above a shallow channel, then turns back under the head surface.
const PROFILE: &[(f32, f32)] = &[
    (0., 1.68),
    (0.10, 1.66),
    (0.2, 1.61),
    (0.3, 1.53),
    (0.4, 1.41),
    (0.5, 1.28),
    (0.6, 1.14),
    (0.7, 1.00),
    (0.78, 0.86),
    (0.83, 0.75),
    (0.865, 0.73),
    (0.89, 0.84),
    (0.918, 1.05),
    (0.944, 1.13),
    (0.966, 1.06),
    (0.984, 0.82),
    (0.993, 0.48),
    (1., -0.95),
];

#[derive(Clone, Copy)]
enum Shield {
    Dorsal,
    LateralPair,
}

impl Shield {
    // Wrap the plates around the same sections as the underlying skin.
    // Pitch runs from the crown down to the nose, latitude out to the eyes.
    fn point(self, u: f32, v: f32, height: f32) -> V {
        let (pitch, latitude, h) = match self {
            Self::Dorsal => (
                0.34 + 0.925 * u + (0.155 * u - 0.13) * v * v + 0.06 * u * (1. - u * u),
                0.735 * v * (1. - 0.16 * u + 0.06 * u * u - 0.045 * v.powi(6)),
                height * (0.82 + 0.12 * u - 0.08 * v * v),
            ),
            Self::LateralPair => {
                // Two cheeks cup the appendage bases and join across
                // the front in a narrow neck, with no seam at the midline.
                let lobe = 1. - (-8. * v.powi(4)).exp();
                (
                    1.373 - 0.025 * lobe + u * (0.057 + 0.64 * lobe),
                    1.18 * v,
                    height * (0.39 + 0.41 * lobe),
                )
            }
        };
        let (s, c) = pitch.sin_cos();
        let (l, k) = latitude.sin_cos();
        let x = 0.124 + 0.019 * s * k;
        let V(w, back, belly) = cuticle::section(x);
        let y = c * k;
        let z = l;
        let inv = 1. / y.hypot(z).max(1e-6);
        let p = V(x, y * inv * if y > 0. { back } else { belly }, z * inv * w);
        let out = V(s * k, y, 0.68 * z).unit();
        p + out * (0.001 * h)
    }

    fn build(self, mesh: &mut Mesh, id: usize, tint: V) {
        let material = match self {
            Self::Dorsal => 34,
            Self::LateralPair => 35,
        };
        let skin = part(id, material, tint);
        mesh.grid(SIDES, PROFILE.len() - 1, |col, row| {
            let a = TAU * (col % SIDES) as f32 / SIDES as f32;
            let (s, c) = a.sin_cos();
            let sample = |i: usize| {
                let (r, h) = PROFILE[i];
                self.point(r * c, r * s, h)
            };
            let p = sample(row);
            let (r, h) = PROFILE[row];
            let (u, v) = (r * c, r * s);
            let n = if row == 0 {
                (self.point(0., 0.01, h) - self.point(0., -0.01, h))
                    .unit()
                    .cross(self.point(0.01, 0., h) - self.point(-0.01, 0., h))
                    .unit()
            } else {
                let tangent = self.point(u - 0.002 * s, v + 0.002 * c, h)
                    - self.point(u + 0.002 * s, v - 0.002 * c, h);
                let mut along = (p - sample(row - 1)).unit();
                if row + 1 < PROFILE.len() {
                    along = along + (sample(row + 1) - p).unit();
                }
                tangent.cross(along).unit()
            };
            skin.v(p, n, u, v, 0.)
        });
    }
}

// The soft tissue around the insertions is a reconstruction. Work in mm
// on one side of the head, mirroring the result across the midline.
struct Edge {
    a: V,
    span: V,
    inward: V,
    scale: f32,
    projection: V,
}

struct Sockets {
    eye: (V, V),
    limb: (V, V),
    edges: Vec<Edge>,
}

impl Sockets {
    fn new() -> Self {
        let (eye, axis) = super::eyes::stalk(1.);
        let limb = super::appendage(1., 1. / 14.);
        let mut edges = Vec::new();
        for plate in [Shield::Dorsal, Shield::LateralPair] {
            // Trace the actual turned-under edges. Zero height is the
            // original head surface, not the top of the raised rim.
            let at = |i: f32, h| {
                let (s, c) = (TAU * i / SIDES as f32).sin_cos();
                plate.point(c, s, h) * 1000.
            };
            for i in 0..SIDES / 2 {
                let i = i as f32;
                let a = at(i, 0.);
                let rise = at(i + 0.5, 1.) - at(i + 0.5, 0.);
                let span = at(i + 1., 0.) - a;
                edges.push(Edge {
                    a,
                    span,
                    projection: span / span.dot(span),
                    inward: span.cross(rise).unit(),
                    scale: rise.len(),
                });
            }
        }
        Self {
            eye: (eye * 1000., axis),
            limb: (limb * 1000., (super::appendage(1., 2. / 14.) - limb).unit()),
            edges,
        }
    }

    fn fit(&self, p: V) -> (V, f32) {
        let q = V(p.0, p.1, p.2.abs()) * 1000.;
        // Signed distance to each cuff, measured perpendicular to its axis.
        let distance = |(origin, axis): (V, V)| (q - origin).cross(axis).len();
        let eye = distance(self.eye) - 9.;
        let limb = distance(self.limb) - 7.8;
        let bell = |x: f32| (-x * x).exp();
        let fade = ((q.0 - 111.6) / 5.).clamp(0., 1.);
        let fade = fade * fade * (3. - 2. * fade);
        // A broad buttress trails the stalk. A lower, tighter lip cups
        // the moving appendage. The two meet in a shallow saddle.
        let brow = bell((eye - 1.85) / 3.85);
        let cuff = bell((limb - 1.55) / 3.0);
        let furrow = bell((eye - 5.) / 2.2) * bell((limb - 4.) / 4.5);
        let mut h = 1.65 * brow + 1.24 * cuff
            - 0.78 * furrow
            - 1.15 * bell((eye - 0.12) / 1.15)
            - 0.91 * bell((limb - 0.15) / 1.15);
        let mut occlusion = 0.28 * bell(eye / 1.3) + 0.28 * bell(limb / 1.4) + 0.13 * furrow;
        let out = V((q.0 - 124.).max(0.), q.1, 0.46 * q.2 * p.2.signum()).unit();

        // Let the skin rise to support the rim near a socket and dip
        // between supports. Keep the whole return buried even in a dip.
        let mut nearest = f32::INFINITY;
        let mut seat = None;
        for e in &self.edges {
            let v = q - e.a;
            let t = v.dot(e.projection).clamp(0., 1.);
            let delta = v - e.span * t;
            let d = delta.dot(delta);
            if d < nearest {
                nearest = d;
                seat = Some((e, delta));
            }
        }
        if let Some((edge, delta)) = seat {
            let d = nearest.sqrt();
            let support = (brow + cuff + 0.48 * bell(q.2 / 5.)).min(1.);
            let contact = edge.scale * (-0.34 + 0.75 * support);
            let t = ((d - 0.55) / 3.4).clamp(0., 1.);
            let w = 1. - t * t * (3. - 2. * t);
            if edge.inward.dot(delta) > 0. {
                h = contact * w;
            } else {
                h += (contact - h) * w;
            }
            occlusion += 0.30 * (1. - 0.57 * support) * bell(d / 1.12);
        }

        (p + out * (h * fade * 0.001), 1. - occlusion * fade)
    }
}

pub(super) fn seat(p: V) -> (V, f32) {
    static SOCKETS: std::sync::LazyLock<Sockets> = std::sync::LazyLock::new(Sockets::new);
    SOCKETS.fit(p)
}

pub(super) fn build(mesh: &mut Mesh, id: usize, tint: V) {
    Shield::Dorsal.build(mesh, id, tint);
    Shield::LateralPair.build(mesh, id, tint);
}

// The first segment emerges under the cheek. Use one continuous mesh
// through the flexible collar and the next segment to keep the joint
// sealed as the paired appendages sweep inward.
pub(super) fn basal_joint(mesh: &mut Mesh, skin: Skin, a: V, b: V, radius: f32) {
    let along = (b - a).unit();
    let side = along.cross(V::UP).unit();
    let up = side.cross(along);
    // Axial distance from the joint, radius, relative pigmentation.
    let cuff = [
        (-0.013, 0.0074, 0.90),
        (-0.008, 0.0080, 0.83),
        (-0.0045, 0.0081, 0.91),
        (-0.0025, 0.00775, 1.),
        (-0.0016, 0.0073, 0.93),
        (-0.0009, 0.00675, 0.75),
        (-0.0004, 0.00643, 0.81),
        (0., radius, 1.),
        ((b - a).len(), radius * 0.82, 1.),
    ];
    mesh.grid(28, cuff.len() - 1, |col, i| {
        let (s, c) = (TAU * (col % 28) as f32 / 28.).sin_cos();
        let (x, r, value) = cuff[i];
        let radial = up * c + side * s;
        let p = a + along * x + radial * r;
        let (x0, r0, _) = cuff[i.saturating_sub(1)];
        let (x1, r1, _) = cuff[(i + 1).min(cuff.len() - 1)];
        let n = (radial * (x1 - x0) - along * (r1 - r0)).unit();
        Skin {
            tint: skin.tint * value,
            ..skin
        }
        .v(p, n, 0., 0., 0.)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::spine;

    #[test]
    fn plates_close_and_turn_back_into_the_head() {
        for shield in [Shield::Dorsal, Shield::LateralPair] {
            let mut mesh = Mesh::default();
            shield.build(&mut mesh, 0, V::default());
            for tri in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize]);
                if b.p != a.p {
                    let face = (b.p - a.p).cross(c.p - a.p);
                    assert!(
                        face.dot(a.n + b.n + c.n) > 0.,
                        "folded at {tri:?}, {:?}",
                        a.p
                    );
                }
            }
            for (i, ring) in mesh.vertices.chunks_exact(SIDES + 1).enumerate() {
                assert!(ring[0] == ring[SIDES]);
                for v in ring {
                    assert!((v.n.len() - 1.).abs() < 1e-5);
                    let V(x, y, z) = v.p;
                    let V(w, back, belly) = cuticle::section(x);
                    let height = if y > 0. { back } else { belly };
                    let inside = w > 0. && (y / height).hypot(z / w) < 1.;
                    assert_eq!(inside, i == PROFILE.len() - 1, "row {i} at {:?}", v.p);
                    assert!(x > spine::station(0) && y.abs() < 0.025);
                }
            }
        }
    }

    // Cast radial rays against the actual triangulated head beneath each plate.
    #[test]
    fn tissue_stays_between_the_rim_and_its_return() {
        let mut skin = Mesh::default();
        cuticle::body(&mut skin, 0, V::default());
        let center = V(0.124, 0., 0.);
        let clearance = |p: V| {
            let dir = (p - center).unit();
            for tri in skin.indices.chunks_exact(3) {
                let a = skin.vertices[tri[0] as usize].p;
                if (a - p).dot(a - p) > 0.006_f32.powi(2) {
                    continue;
                }
                let b = skin.vertices[tri[1] as usize].p - a;
                let c = skin.vertices[tri[2] as usize].p - a;
                let n = b.cross(c);
                let det = n.dot(dir);
                if det <= 0. {
                    continue;
                }
                let q = (p - a).cross(dir);
                let u = q.dot(b) / det;
                let v = -q.dot(c) / det;
                if u >= -0.0001 && v >= -0.0001 && u + v <= 1.0001 {
                    return 1000. * (p - a).dot(n) / det;
                }
            }
            panic!("no surface at {p:?}");
        };
        for shield in [Shield::Dorsal, Shield::LateralPair] {
            let mut mesh = Mesh::default();
            shield.build(&mut mesh, 0, V::default());
            for (i, ring) in mesh.vertices.chunks_exact(SIDES + 1).enumerate() {
                // The last two intermediate rows round over into the
                // skin, so the intersection may move across either one.
                let buried = i == PROFILE.len() - 1;
                if i >= PROFILE.len() - 3 && !buried {
                    continue;
                }
                let mut min = f32::INFINITY;
                let mut max = f32::NEG_INFINITY;
                for v in ring {
                    let gap = clearance(v.p);
                    assert!(
                        if buried { gap < 0. } else { gap > 0. },
                        "row {i} at {:?}, gap {gap} mm",
                        v.p
                    );
                    min = min.min(gap);
                    max = max.max(gap);
                }
                if i == PROFILE.len() - 5 {
                    assert!(max - min > 0.4, "rim has lost its variation in exposure");
                }
            }
        }
    }
}
