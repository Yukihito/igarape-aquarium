//! Seven separate transverse plates. +X points towards the head. The same
//! seam locates the free edge of one plate and the shelf of its neighbour.
use super::{Mesh, Skin, V, bell, ease};
use std::f32::consts::PI;

pub(super) const COUNT: usize = 7;
pub(super) const FLEX: f32 = 0.067;
pub(super) const EXTEND: f32 = 0.035;
pub(super) const PITCH: f32 = 4.03;

// Transverse axis through the two axial furrows, in model mm.
pub(super) fn hinge(index: usize) -> V {
    V(
        14.26 - PITCH * index as f32,
        9.50 - 0.50 * index as f32 / COUNT as f32,
        0.,
    )
}

pub(super) struct Seam {
    pub x: f32,
    pub y: f32,
    pub lap: f32,
}

pub(super) fn seam(index: usize, r: f32) -> Seam {
    let f = index as f32 / COUNT as f32;
    let radius = 7.55 - 0.68 * f;
    let axis = (r / radius).min(1.);
    let wing = ((r - radius) / 15.7).max(0.);
    let dome = (1. - axis.powi(3)).sqrt() * ease((1. - axis) / 0.14);
    let groove = bell((r - radius) / 0.72);
    let x = hinge(index).0 + (if index == 0 { 0.10 } else { 0.52 }) * (1. - axis * axis)
        - (0.40 + 2.54 * f) * wing * wing;
    let y = 10.06 - 0.50 * f + (3.32 - 0.46 * f) * dome
        - 0.56 * groove
        - 4.45 * ease((wing - 0.22) / 0.80);
    // Crescent-shaped half-ring and a much narrower pleural overlap.
    let lap = 0.47 + 0.97 * (1. - axis * axis) + 0.22 * ease(wing / 0.50);
    Seam { x, y, lap }
}

// Closed sagittal section in traversal order, beginning under the rear
// rim. Longitudinal position, height in mm and local shading. Positions
// 0..1 span a single pitch and 1..2 span the anterior overlap.
// The small return on the underside leaves space for the next half-ring.
const SECTION: [(f32, f32, f32); 24] = [
    (0.00, 0.34, 0.42),
    (-0.014, 0.46, 0.76),
    (-0.009, 0.61, 1.04),
    (0.019, 0.72, 1.13),
    (0.069, 0.77, 1.02),
    (0.114, 0.78, 0.92),
    (0.195, 1.00, 1.00),
    (0.315, 1.23, 1.04),
    (0.432, 1.32, 1.04),
    (0.510, 1.33, 1.02),
    (0.600, 1.25, 1.01),
    (0.703, 1.07, 0.98),
    (0.780, 0.74, 0.92),
    (0.829, 0.31, 0.75),
    (0.861, 0.035, 0.51),
    (0.898, -0.03, 0.46),
    (0.944, 0.068, 0.73),
    (1.00, 0.095, 0.39),
    (1.55, 0.015, 0.40),
    (2.0, -0.18, 0.38),
    (1.94, -0.51, 0.44),
    (0.90, -0.65, 0.50),
    (0.54, -0.53, 0.59),
    (0.36, 0.24, 0.54),
];

fn section(j: usize, z: f32) -> [(V, f32); SECTION.len()] {
    let r = z.abs();
    let f = j as f32 / (COUNT - 1) as f32;
    let radius = 7.48 - 0.68 * f;
    let out = ((r - radius) / (width(j) - radius)).max(0.);
    let wing = ease((r - radius + 0.92) / 1.95);
    let tip = ease((out - 0.63) / 0.37);
    let rear = seam(j + 1, r);
    let front = seam(j, r);
    let pitch = front.x - rear.x;
    let ridge = bell(r / (1.40 - 0.24 * f));
    let sweep = (4.7 + 1.86 * f) * tip;
    let s = 1. - 0.989 * tip;
    let corner = bell((r - radius) / 0.72);
    SECTION.map(|(u, h, tone)| {
        // The pleural furrow sweeps back across each side. Shift its
        // sample points with the furrow rather than undersampling the lip.
        let side = wing * (1. - tip);
        let v = u
            - 0.22 * out * side * bell((u - 0.50) / 0.28)
            - 0.055 * ridge * ease((u - 0.60) / 0.26) * ease((1. - u) / 0.14);
        let axial = 1. - wing;
        let slot = bell((u - 0.50) / 0.099) * side * ease(h / 0.70);
        let thorn = bell((u - 0.36) / 0.21) * ridge * ease(h / 0.80);
        let length = if u <= 1. {
            v * pitch
        } else {
            pitch + (u - 1.) * front.lap
        };
        let x = rear.x + (1. - s) * pitch * 0.50 + length * s - sweep;
        let rise = h * (1. + 0.40 * axial) + (0.67 - 0.22 * f) * thorn - 0.74 * slot;
        let y = rear.y + (front.y - rear.y) * v.min(1.) + rise * (1. - 0.94 * tip) - 0.72 * tip;
        let tint = tone * (1. + 0.055 * axial - 0.16 * corner - 0.24 * slot + 0.08 * thorn);
        (V(x, y, z), tint)
    })
}

fn width(j: usize) -> f32 {
    let f = j as f32 / (COUNT - 1) as f32;
    23.65 + 1.25 * (PI * f).sin() - 2.1 * f * f
}

const N: usize = SECTION.len();
type Slice = [(V, f32); N];

fn tangent(slice: &Slice, k: usize) -> V {
    let a = (slice[k].0 - slice[(k + N - 1) % N].0).unit();
    let b = (slice[(k + 1) % N].0 - slice[k].0).unit();
    (a + b).unit()
}

// The inspection mesh samples a second point on each arc. Keep short
// bevels local by scaling each Hermite tangent to the length of its chord.
fn sample(slice: &Slice, k: usize, half: bool) -> (V, f32, V) {
    let (p, tone) = slice[k];
    let a = tangent(slice, k);
    if !half {
        return (p, tone, a);
    }
    let next = (k + 1) % N;
    let (q, c) = slice[next];
    let b = tangent(slice, next);
    let chord = q - p;
    let mid = (p + q) * 0.5 + (a - b) * (0.125 * chord.len());
    (mid, 0.5 * (tone + c), chord.unit() * 1.5 - (a + b) * 0.25)
}

fn span(j: usize, t: f32) -> f32 {
    // All plates sample the same lateral stations across the sliding
    // surfaces, including the steep axial furrows. Only the spines diverge.
    let outer = (t.abs() - 0.75).max(0.) * 4.;
    t * 22. + t.signum() * outer * (width(j) - 22.)
}

fn tergite(m: &mut Mesh, skin: Skin, j: usize, d: usize) {
    let cols = 64 * d - 2;
    let rows = N * d;
    let slices: Vec<_> = (0..=cols)
        .map(|i| {
            let t = (i as f32 + 1.) / (32 * d) as f32 - 1.;
            section(j, span(j, t))
        })
        .collect();
    let start = m.vertices.len() as u32;
    m.grid(cols, rows, |i, row| {
        let k = (row / d) % N;
        let half = row % d != 0;
        let (p, tone, along) = sample(&slices[i], k, half);
        let cross = sample(&slices[(i + 1).min(cols)], k, half).0
            - sample(&slices[i.saturating_sub(1)], k, half).0;
        let n = cross.cross(along).unit();
        // Negative V marks the smoother, recessed articulating surface.
        let t = row as f32 / d as f32;
        let polish = ease((t - 13.) / 2.) * ease((21. - t) / 1.5);
        let mut v = skin.v(p * 0.001, n, i as f32 / cols as f32, -polish, 0.);
        v.tint = skin.tint * tone;
        v
    });
    // Taper each free pleural spine to a single vertex.
    let stride = (cols + 1) as u32;
    for (end, s) in [(start, -1.), (start + cols as u32, 1.)] {
        let p = section(j, s * width(j))[0].0;
        let tip = m.vertices.len() as u32;
        m.vertices
            .push(skin.v(p * 0.001, V(-1., -0.26, s).unit(), 0., 0., 0.));
        for i in 0..rows as u32 {
            let a = end + i * stride;
            let b = a + stride;
            m.indices
                .extend(if s < 0. { [tip, a, b] } else { [tip, b, a] });
        }
    }
}

// Flexible ventral cuticle behind the joints. Each strip joins the next
// at a seam and rises on either side of the leg bases into the axial lobe.
fn lining(m: &mut Mesh, skin: Skin, j: usize, d: usize) {
    let surface = |u: f32, v: f32| {
        let z = (u * 2. - 1.) * 8.25;
        let r = z.abs();
        let front = seam(j, r);
        let rear = seam(j + 1, r);
        let fold = (PI * v).sin().powi(2);
        let y = 7.72 + 1.25 * ease((r - 5.) / 3.25)
            - 0.25 * fold
            - 0.23 * j as f32 / 6.
            - 0.23 * (1. - v) / 6.;
        V(rear.x + (front.x - rear.x) * v, y, z)
    };
    m.patch(24 * d, 6 * d, |u, v| {
        let p = surface(u, v);
        let a = surface(u + 0.002, v) - surface(u - 0.002, v);
        let b = surface(u, v + 0.002) - surface(u, v - 0.002);
        let mut q = skin.v(p * 0.001, b.unit().cross(a.unit()).unit(), u, v, 0.);
        q.tint = V(0.138, 0.104, 0.071) * (0.78 + 0.22 * (PI * v).sin());
        q
    });
}

pub(super) fn build(m: &mut Mesh, skin: Skin, d: usize) {
    for j in 0..COUNT {
        let start = m.vertices.len();
        tergite(m, skin, j, d);
        super::bind(m, start, j + 1);
        let start = m.vertices.len();
        lining(m, skin, j, d);
        super::bind_lining(m, start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn contour(j: usize, z: f32, d: usize) -> Vec<V> {
        let slice = section(j, z);
        (0..=N * d)
            .map(|i| sample(&slice, (i / d) % N, i % d != 0).0)
            .collect()
    }
    fn crosses(a: V, b: V, c: V, d: V) -> bool {
        let opposite =
            |a: V, b: V, c: V, d: V| (b - a).cross(c - a).2 * (b - a).cross(d - a).2 < 0.;
        opposite(a, b, c, d) && opposite(c, d, a, b)
    }

    #[test]
    fn half_rings_fit_under_the_preceding_rims_throughout_the_stride() {
        for angle in [-FLEX, -FLEX * 0.5, 0., EXTEND * 0.5, EXTEND] {
            let (s, c) = angle.sin_cos();
            for d in [1, 2] {
                for j in 1..COUNT {
                    for i in 0..=(width(j - 1).min(width(j)) * 10.) as usize {
                        let z = i as f32 * 0.1;
                        let mut over = contour(j - 1, z, d);
                        let pivot = hinge(j);
                        for v in &mut over {
                            let q = *v - pivot;
                            *v = pivot + V(c * q.0 - s * q.1, s * q.0 + c * q.1, q.2);
                        }
                        let under = contour(j, z, d);
                        let back = over.iter().map(|v| v.0).fold(f32::INFINITY, f32::min);
                        let front = under.iter().map(|v| v.0).fold(f32::NEG_INFINITY, f32::max);
                        if z <= 16. {
                            assert!(
                                front - back > if angle == 0. { 0.38 } else { 0.1 },
                                "lap {angle} j{j} z{z}"
                            );
                            // Compare the return above the joint with the top
                            // of the half-ring directly underneath it.
                            if angle == 0. {
                                assert!(over[0].1 > under[17 * d].1 + 0.12);
                            }
                        }
                        for a in over.windows(2) {
                            if a[0].0.min(a[1].0) > front {
                                continue;
                            }
                            for b in under.windows(2) {
                                assert!(
                                    !crosses(a[0], a[1], b[0], b[1]),
                                    "{angle} j={j}, z={z}, d={d}: {a:?} crosses {b:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
