// A short shaft precedes the more strongly articulated, spiny region
// (Pates et al. 2019, fig. 1; De Vivo et al. 2021, fig. 1). The socket,
// oblique fold and exact shaft section are reconstruction choices.
use super::{Mesh, Skin, TAU, V, cuticle::RIM, rod};
use crate::abi::Vertex;

pub(super) fn insertion(side: f32) -> (V, V) {
    (
        V(0.136, -0.0106, 0.0166 * side),
        V(0.70, -0.48, 0.53 * side).unit(),
    )
}

fn joint(side: f32, j: usize) -> V {
    let f = j as f32 / 14.;
    let a = f * 2.24 - 0.39;
    // Rise gently from beneath the cheek into the original distal arc.
    let t = ((7. - j as f32) / 5.).max(0.);
    V(
        0.129 + 0.049 * (a.sin() + 0.38) + 0.006 * t,
        -0.007 + 0.015 * (a.cos() - 0.93) - 0.0027 * t * t,
        side * (0.018 + 0.013 * (f * 3.9).sin()),
    )
}

fn radius(j: usize) -> f32 {
    0.007 * (1. - 0.87 * j as f32 / 14.)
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
        let phase = if side > 0. { 5 } else { RIM / 2 - 5 };
        let col = (k + phase) % RIM;
        let (s, c) = (TAU * (col as f32 / RIM as f32)).sin_cos();
        let basis = |d: V| {
            let x = d.cross(V::UP).unit();
            (x, d.cross(x))
        };
        let (x, y) = basis(tangent);
        if i == last {
            return end + (x * c + y * s) * radius(2);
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
        Skin { tint, ..skin }.v(p, n, 0., 0., 0.)
    });
}

pub(super) fn build(m: &mut Mesh, skin: Skin, side: f32, rim: &[Vertex; RIM]) {
    shaft(m, skin, side, rim);
    for j in 2..14 {
        let f = j as f32 / 14.;
        let a = joint(side, j);
        let b = joint(side, j + 1);
        let r = radius(j);
        rod(m, skin, a, b, r, r * 0.82, if j == 2 { RIM } else { 14 });
        if j > 2 {
            m.ellipsoid(a, V(1., 1., 1.) * r * 0.91, skin, 10);
        }
        let tip = a + V(-(0.004 + 0.01 * f), -0.012, -0.009 * side) * (1. - 0.64 * f);
        rod(m, skin, a, tip, r * 0.37, 0.00013, 7);
        rod(
            m,
            skin,
            a.lerp(tip, 0.62),
            tip + V(0.003, 0., 0.),
            r * 0.17,
            0.00009,
            6,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{carapace, cuticle, part};

    #[test]
    fn shaft_meets_the_head_and_first_spiny_segment() {
        let mut head = Mesh::default();
        let skin = part(0, 4, V::UP);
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
            shaft(&mut m, skin, side, &rim);
            let end = m.vertices.len();
            let a = joint(side, 2);
            rod(
                &mut m,
                skin,
                a,
                joint(side, 3),
                radius(2),
                radius(2) * 0.82,
                RIM,
            );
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
                let distal = m.vertices[end - RIM - 1 + i].p;
                assert!(m.vertices[end..end + RIM].iter().any(|w| w.p == distal));
            }
            for tri in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| m.vertices[tri[k] as usize]);
                // Sweep in Metal is purely lateral. A separating plane
                // along either X or Y clears the plates at every phase.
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
