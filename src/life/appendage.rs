// A short shaft precedes the more strongly articulated, spiny region
// (Pates et al. 2019, fig. 1; De Vivo et al. 2021, fig. 1). The socket,
// oblique fold and exact shaft section are reconstruction choices.
use super::{Mesh, Skin, TAU, V, cuticle::RIM};
use crate::abi::Vertex;

mod flex;
pub use flex::Touch;
pub(super) use flex::{Rotation, hooks, sample};

// The appendage uses uv for the proximal podomere (P1 = 0) and the
// contribution of its distal neighbour. Only blend across the folds.
// The unused flap motion channel carries optical thickness in mm.
fn binding(j: usize, u: f32) -> [f32; 2] {
    let near = u < 0.5;
    let lower = if near { j - 2 } else { j - 1 };
    if lower >= 13 {
        return [13., 0.];
    }
    let x = (0.5 + (if near { u } else { u - 1. }) / 0.64).clamp(0., 1.);
    [lower as f32, x * x * (3. - 2. * x)]
}

pub(super) fn insertion(side: f32) -> (V, V) {
    (
        V(0.136, -0.0106, 0.0166 * side),
        V(0.70, -0.48, 0.53 * side).unit(),
    )
}

fn joint(side: f32, j: usize) -> V {
    // Stations along the resting arc (mm). The third podomere is short.
    let (x, y, z) = [
        (150.19, -8.69, 24.87),
        (156.82, -7.74, 27.64),
        (161.78, -7.45, 29.2),
        (168.83, -7.56, 30.69),
        (174.95, -8.38, 30.95),
        (180.65, -9.78, 30.07),
        (185.73, -11.51, 28.29),
        (190.12, -13.49, 25.71),
        (193.47, -15.65, 22.53),
        (195.64, -17.96, 19.0),
        (196.58, -20.34, 15.4),
        (196.27, -22.73, 12.18),
        (194.72, -25.08, 9.65),
        (192.6, -26.8, 8.32),
    ][j - 2];
    V(x, y, z * side) * 0.001
}

const SHAFT_RADIUS: f32 = 0.00613;

fn shaft_phase(side: f32) -> usize {
    if side > 0. { 5 } else { RIM / 2 - 5 }
}

fn shaft(m: &mut Mesh, skin: Skin, side: f32, rim: &[Vertex; RIM]) {
    let (_, axis) = insertion(side);
    let end = joint(side, 2);
    let tangent = (joint(side, 3) - end).unit();
    // Cross sections in mm. The first ring is taken directly from the
    // head. A recessed membrane separates the socket lip from the shaft.
    // Forward, vertical, lateral, half-width, half-height, tilt, tone.
    let sections = [
        (0., 0., 0., 0., 0., 0., 1.),
        (137.1, -11.35, 17.43, 6.1, 6.45, 0., 0.98),
        (137.7, -11.72, 17.9, 5.65, 5.92, 0., 0.91),
        (138.1, -11.91, 18.2, 5.18, 5.55, 0., 0.69),
        (138.6, -12.02, 18.5, 5.18, 5.51, 0., 0.72),
        (139.3, -12.15, 18.95, 5.48, 5.9, 0., 0.91),
        (140.3, -12.15, 19.55, 5.59, 6.13, 0.05, 1.),
        (142.5, -11.85, 20.8, 5.51, 6.17, 0.55, 1.),
        (143.9, -11.35, 21.6, 5.37, 6.01, 0.94, 0.95),
        (144.5, -11.10, 21.95, 5.15, 5.7, 1.05, 0.80),
        (145.1, -10.89, 22.3, 5.10, 5.67, 1.10, 0.78),
        (145.6, -10.68, 22.56, 5.44, 6., 1.03, 0.96),
        (146.4, -10.35, 22.98, 5.65, 6.19, 0.87, 1.),
        (148.4, -9.45, 24., 5.70, 6.05, 0.43, 0.98),
        (149.4, -9.02, 24.53, 5.63, 5.85, 0.1, 0.86),
    ];
    let last = sections.len();
    let point = |i: usize, k: usize| {
        let k = k % RIM;
        let v = rim[k];
        if i == 0 {
            return v.p;
        }
        // Align the first meridian with the rear of the opening. The
        // opposite rim already runs backwards, so mirror only the phase.
        let phase = shaft_phase(side);
        let col = (k + phase) % RIM;
        let (s, c) = (TAU * (col as f32 / RIM as f32)).sin_cos();
        let basis = |d: V| {
            let x = d.cross(V::UP).unit();
            (x, d.cross(x))
        };
        let (x, y) = basis(tangent);
        if i == last {
            return end + (x * c + y * s) * SHAFT_RADIUS;
        }
        let (f, h, w, rx, ry, tilt, _) = sections[i];
        let center = V(f, h, side * w) * 0.001;
        let d = axis.lerp(tangent, ((f - 137.) / 10.).clamp(0., 1.)).unit();
        let (x, y) = basis(d);
        let mut p = center + (x * (rx * c) + y * (ry * s) + d * (tilt * s)) * 0.001;
        if i <= 2 {
            // Ease out the different widths of the skin patches.
            let anchor = v.p + axis * 0.001;
            p = anchor.lerp(p, if i == 1 { 0.55 } else { 0.87 });
        }
        p
    };
    m.grid(RIM, last, |k, i| {
        let p = point(i, k);
        let n = if i == 0 {
            rim[k % RIM].n
        } else if i == last {
            (p - end).unit()
        } else {
            let along = (p - point(i - 1, k)).unit() + (point(i + 1, k) - p).unit();
            let around = point(i, k + 1) - point(i, k + RIM - 1);
            around.cross(along).unit()
        };
        let tint = if i == 0 {
            rim[k % RIM].tint
        } else {
            skin.tint * sections.get(i).map_or(1., |s| s.6)
        };
        let u = match last - i {
            0 => 0.,
            1 => -0.106,
            2 => -0.25,
            _ => -1.,
        };
        let thickness = match i {
            0 => 13.,
            3 | 4 | 8 | 9 => 3.,
            i if i == last => SHAFT_RADIUS * 2000.,
            _ => 2. * sections[i].3,
        };
        Skin { tint, ..skin }.v(p, n, 0., binding(2, u)[1], thickness)
    });
}

// Daley & Edgecombe (2014), figs. 12–13 and Briggs (1979), fig. 15.
// Count the shaft as P1. P2–14 share one skin across the oblique folds.
// Thickness and roll in life are inferred, following the lenticular section
// in De Vivo et al. (2021), supplementary material §1a.
#[derive(Clone, Copy)]
struct Section {
    p: V,
    axis: V,
    across: V,
    ventral: V,
    h: f32,
    w: f32,
}

fn section(side: f32, j: usize, t: f32) -> Section {
    // Reconstruct the blade in its plane of flexion, including the inward
    // curl at the tip. A world-up frame would roll over on the final bend.
    let tangent = |i| match i {
        2 => joint(side, 3) - joint(side, 2),
        15 => joint(side, 15) - joint(side, 14),
        _ => joint(side, i + 1) - joint(side, i - 1),
    };
    let axis = tangent(j).unit().lerp(tangent(j + 1).unit(), t).unit();
    let ventral = axis.cross(V(0., -0.71 * side, 0.72)).unit();
    let across = ventral.cross(axis);
    let interpolate = |r: [f32; 14]| (r[j - 2] * (1. - t) + r[j - 1] * t) * 0.001;
    Section {
        p: joint(side, j).lerp(joint(side, j + 1), t),
        axis,
        across,
        ventral,
        h: interpolate([
            6.13, 6., 5.65, 5.3, 4.93, 4.55, 4.17, 3.78, 3.32, 2.86, 2.4, 1.98, 1.56, 1.05,
        ]),
        w: interpolate([
            6.13, 3.55, 2.93, 2.58, 2.31, 2.09, 1.88, 1.71, 1.52, 1.35, 1.17, 0.99, 0.82, 0.55,
        ]),
    }
}

// Close a sweep with one fan, avoiding zero-area faces at a collapsed ring.
fn cap(m: &mut Mesh, cols: usize, tip: Vertex) {
    let end = m.vertices.len() as u32;
    let start = end - cols as u32 - 1;
    m.vertices.push(tip);
    for k in start..end - 1 {
        m.indices.extend_from_slice(&[k, k + 1, end]);
    }
}

fn blade(m: &mut Mesh, skin: Skin, side: f32) {
    // Position, expansion of the flexible area towards the belly, relief,
    // pigment. The shell overhangs the membrane slightly at its distal lip.
    let profile = [
        (0., 0., 0.884, 0.68),
        (0.035, 0.040, 0.91, 0.79),
        (0.07, 0.042, 0.978, 0.965),
        (0.205, 0.035, 1., 1.),
        (0.425, 0., 1.01, 1.),
        (0.60, -0.015, 1.01, 1.),
        (0.81, -0.085, 1.019, 1.),
        (0.917, -0.111, 1.034, 1.04),
        (0.952, -0.109, 1.012, 0.98),
        (0.977, -0.098, 0.915, 0.80),
    ];
    let rows = 13 * profile.len();
    // Reuse the entire shaft rim and halve the sampling density beyond
    // it. Rotate the meridians into the plane of flexion before stitching.
    const COLS: usize = RIM / 2;
    let start = m.vertices.len();
    let roll = if side > 0. { RIM / 8 } else { RIM - RIM / 8 };
    let rim = |k| start - RIM - 1 + (k + roll + RIM - shaft_phase(side)) % RIM;
    let mut points = Vec::with_capacity((rows + 1) * COLS);
    for k in 0..COLS {
        let [a, b, c] = [2 * k, 2 * k + 1, 2 * k + 2].map(|col| rim(col) as u32);
        let d = (start + k) as u32;
        m.indices
            .extend_from_slice(&[a, b, d, b, d + 1, d, b, c, d + 1]);
        points.push((
            m.vertices[a as usize].p,
            1.,
            [0., 0.5],
            SHAFT_RADIUS * 2000.,
        ));
    }
    for i in 1..=rows {
        let j = (2 + i / profile.len()).min(14);
        let (t, spread, relief, tone) = profile[i % profile.len()];
        for k in 0..COLS {
            let (s, c) = (TAU * (k as f32 / COLS as f32)).sin_cos();
            let u = if i == rows {
                1.
            } else {
                t + spread * (0.5 + 0.5 * s)
            };
            let b = section(side, j, u);
            let fade = if j == 2 { u } else { 1. };
            let r = if j == 14 && u > 0.2 {
                1. - 0.71 * u.powi(4)
            } else {
                1. + fade * (relief - 1.)
            };
            // A low ventral boss supports both teeth on P2–10.
            let boss = if j <= 10 {
                (1. - ((u - 0.425) / 0.24).powi(2)).max(0.) * s.max(0.).powi(12)
            } else {
                0.
            };
            let keel = 1. + fade * 0.061 * (-s).max(0.).powi(16) + 0.12 * boss;
            let p = b.p
                + b.across * (b.w * c * r * (1. - fade * 0.22 * s * s + 0.21 * boss))
                + b.ventral * (b.h * s * r * keel);
            // The thin folded membranes span adjacent podomeres.
            let thickness =
                2000. * b.w * r * (1. - 0.84 * fade * (1. - u.min(1. - u) / 0.085).max(0.));
            points.push((p, 1. + fade * (tone - 1.), binding(j, u), thickness));
        }
    }
    m.grid(COLS, rows - 1, |k, row| {
        let i = row + 1;
        let at = |k: usize, i: usize| points[i * COLS + k % COLS].0;
        let (p, tone, [bone, weight], thickness) = points[i * COLS + k % COLS];
        let along = (p - at(k, i - 1)).unit() + (at(k, (i + 1).min(rows)) - p).unit();
        let n = (at(k + 1, i) - at(k + COLS - 1, i)).cross(along).unit();
        Skin {
            tint: skin.tint * tone,
            ..skin
        }
        .v(p, n, bone, weight, thickness)
    });
    let b = section(side, 14, 1.);
    cap(m, COLS, skin.v(b.p + b.axis * 0.00013, b.axis, 13., 0., 0.));
}

#[derive(Clone, Copy)]
struct Spine {
    root: V,
    reach: V,
    bow: V,
    radius: f32,
}

impl Spine {
    fn at(self, t: f32) -> V {
        self.root + self.reach * t + self.bow * (4. * t * (1. - t))
    }

    fn draw(self, m: &mut Mesh, skin: Skin, flat: V, cols: usize) {
        let rings = [
            (0., 1.),
            (0.19, 0.88),
            (0.44, 0.64),
            (0.72, 0.37),
            (0.926, 0.115),
        ];
        m.grid(cols, rings.len() - 1, |k, i| {
            let (t, r) = rings[i];
            let d = (self.reach + self.bow * (4. - 8. * t)).unit();
            let y = d.cross(flat).unit();
            let x = y.cross(d);
            let (s, c) = (TAU * ((k % cols) as f32 / cols as f32)).sin_cos();
            let p = self.at(t) + (x * (0.76 * c) + y * s) * (r * self.radius);
            let n = (x * (c / 0.76) + y * s + d * (self.radius / self.reach.len())).unit();
            Skin {
                tint: skin.tint * (1. - 0.29 * t * t),
                ..skin
            }
            .v(p, n, 0., 0., 2000. * self.radius * r)
        });
        let n = (self.reach - self.bow * 4.).unit();
        cap(
            m,
            cols,
            Skin {
                tint: skin.tint * 0.68,
                ..skin
            }
            .v(self.at(1.), n, 0., 0., 0.),
        );
    }
}

fn endites(m: &mut Mesh, skin: Skin, b: Section, j: usize) {
    // Opposing ranks diverge from a close pair of bases. The trident
    // branches lie fore and aft on each endite, not across the pair.
    let length = [
        4.9, 13.6, 7.9, 12.5, 7.1, 11., 6., 9.1, 5.2, 7.4, 4.1, 3.5, 2.55,
    ][j - 1]
        * 0.001;
    let rake = 0.13 + 0.55 * (j as f32 / 13.).powi(2);
    for sign in [-1., 1.] {
        let outward = b.across * sign;
        let (depth, gap) = match j {
            1 => (0.79, 0.125),
            2..=10 => (0.86, 0.044),
            _ => (0.65, 0.32),
        };
        let direction = (b.ventral - b.axis * rake + outward * 0.205).unit();
        let main = Spine {
            root: b.p + b.ventral * (b.h * depth) + outward * (b.w * gap),
            reach: direction * length,
            bow: b.axis * (length * 0.035),
            radius: (b.h * 0.18).min(length * 0.155),
        };
        main.draw(m, skin, outward, 10);
        if (2..=10).contains(&j) {
            for flank in [-1., 1.] {
                let t = 0.46 + 0.025 * flank;
                let offset = (b.axis - direction * direction.dot(b.axis)).unit() * flank;
                Spine {
                    root: main.at(t),
                    reach: (direction + offset * 0.5) * (length * 0.32),
                    bow: offset * (length * 0.014),
                    radius: main.radius * 0.46,
                }
                .draw(m, skin, outward, 7);
            }
        }
    }
}

fn dorsal(b: Section, j: usize) -> Spine {
    let length = [2.1, 2.45, 5.1, 4.75, 4.25][j - 9] * 0.001;
    Spine {
        root: b.p - b.ventral * (b.h * 0.758),
        reach: (b.axis - b.ventral * 0.575) * length,
        bow: -b.ventral * (0.115 * length),
        radius: b.w * 0.445,
    }
}

fn terminal(b: Section) -> [Spine; 2] {
    [(-0.32, 0.0043, 0.00065), (0.36, 0.0026, -0.00017)].map(|(height, length, bend)| Spine {
        root: b.p + b.ventral * (b.h * height),
        reach: (b.axis + b.ventral * (height * 0.85)) * length,
        bow: -b.ventral * bend,
        radius: 0.00051,
    })
}

pub(super) fn build(m: &mut Mesh, skin: Skin, side: f32, rim: &[Vertex; RIM]) {
    shaft(m, skin, side, rim);
    blade(m, skin, side);
    let shaft_axis = (joint(side, 3) - joint(side, 2)).unit();
    let ventral = shaft_axis.cross(V(0., -0.36 * side, 1.)).unit();
    endites(
        m,
        skin,
        Section {
            p: V(0.1458, -0.0106, 0.0227 * side),
            axis: shaft_axis,
            across: ventral.cross(shaft_axis),
            ventral,
            h: 0.006,
            w: 0.0054,
        },
        1,
    );
    for j in 2..=13 {
        let start = m.vertices.len();
        endites(m, skin, section(side, j, 0.43), j);
        if j >= 9 {
            let b = section(side, j, 0.817);
            dorsal(b, j).draw(m, skin, b.across, 10);
        }
        // Each spine and all its barbs belong to the same hard shell,
        // including points that project well into the next segment.
        for v in &mut m.vertices[start..] {
            v.uv = [(j - 1) as f32, 0.];
        }
    }
    let start = m.vertices.len();
    // Two unequal projections on the terminal podomere.
    let b = section(side, 14, 0.63);
    for tip in terminal(b) {
        tip.draw(m, skin, b.across, 10);
    }
    for v in &mut m.vertices[start..] {
        v.uv = [13., 0.];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{carapace, cuticle, part};
    use crate::scene::Material as Mat;

    #[test]
    fn teeth_taper_optically_from_base_to_tip() {
        let mut mesh = Mesh::default();
        Spine {
            root: V::default(),
            reach: V(0.012, 0., 0.),
            bow: V(0., 0.001, 0.),
            radius: 0.0008,
        }
        .draw(&mut mesh, part(0, Mat::Appendage, V::UP), V(0., 0., 1.), 10);
        let (tip, shaft) = mesh.vertices.split_last().unwrap();
        assert_eq!(tip.motion, 0.);
        let mut previous = f32::INFINITY;
        for ring in shaft.chunks_exact(11) {
            let thickness = ring[0].motion;
            assert!(thickness > 0. && thickness < previous);
            assert!(ring.iter().all(|v| v.motion == thickness));
            previous = thickness;
        }
    }

    #[test]
    fn shaft_meets_the_head_and_first_spiny_segment() {
        let mut head = Mesh::default();
        let skin = part(0, Mat::Appendage, V::UP);
        cuticle::body(&mut head, 0, skin.tint);
        let mut plates = Mesh::default();
        carapace::build(&mut plates, 0, skin.tint);
        let front = plates
            .vertices
            .iter()
            .map(|v| v.p.0)
            .fold(f32::NEG_INFINITY, f32::max);
        let bottom = plates
            .vertices
            .iter()
            .map(|v| v.p.1)
            .fold(f32::INFINITY, f32::min);
        for side in [-1., 1.] {
            let rim = cuticle::socket(&head, 0, side);
            let mut m = Mesh::default();
            let mut shaft_only = Mesh::default();
            shaft(&mut shaft_only, skin, side, &rim);
            let end = shaft_only.vertices.len();
            build(&mut m, skin, side, &rim);
            let mut boundary = [0; RIM];
            for tri in head.indices.chunks_exact(3) {
                for k in 0..3 {
                    let a = head.vertices[tri[k] as usize].p;
                    let b = head.vertices[tri[(k + 1) % 3] as usize].p;
                    if let Some(i) = rim.iter().position(|v| v.p == b) {
                        if rim[(i + 1) % RIM].p == a {
                            boundary[i] += 1;
                        }
                    }
                }
            }
            assert_eq!(boundary, [1; RIM]);
            for (i, v) in rim.iter().enumerate() {
                assert_eq!(m.vertices[i].p, v.p);
                assert_eq!(m.vertices[i].n, v.n);
                assert!(v.p.0 < 0.144);
                // No T-junctions where the blade steps down to half as
                // many vertices as the shaft. Each rim edge is used once.
                let a = (end - RIM - 1 + i) as u32;
                let b = (end - RIM - 1 + (i + 1) % RIM) as u32;
                let join = &m.indices[shaft_only.indices.len()..];
                assert_eq!(
                    join.chunks_exact(3)
                        .filter(|tri| tri[0] == a && tri[1] == b)
                        .count(),
                    1
                );
            }
            for v in &m.vertices {
                assert!(v.p.2 * side > 0.0035, "crossed midline {:?}", v.p);
            }
            for tri in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| m.vertices[tri[k] as usize]);
                // Clearance in the reference pose. The animated hinge
                // and midline checks live in flex::tests.
                assert!(
                    a.p.0.min(b.p.0).min(c.p.0) > front || a.p.1.max(b.p.1).max(c.p.1) < bottom,
                    "plate clearance lost at {tri:?}"
                );
                assert!(
                    (b.p - a.p).cross(c.p - a.p).dot(a.n + b.n + c.n) > 0.,
                    "folded face {tri:?} at {:?}",
                    a.p
                );
            }
        }
    }
}
