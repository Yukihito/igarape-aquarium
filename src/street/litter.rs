//! Six waterlogged leaves. Positions and bearings stay fixed after the rain.
use super::{Mesh, PI, Rng, Stones, TAU, V, height};
use crate::scene::Material as Mat;

mod outline;

const COLS: usize = 20;
const STRIDE: usize = COLS + 1;
const ROWS: usize = outline::EDGES[0].len();

// Lift a flexible sheet over the actual stones. First spread the high points
// one cell beyond the contact to clear sharp edges, then relax the lift
// without flattening the natural folds or moving the points of support.
fn settle(points: &mut [crate::Vertex], stones: &Stones) {
    let mut lift: Vec<_> = points
        .iter()
        .map(|v| {
            stones
                .top(v.p)
                .map_or(0., |rock| (rock + 0.00042 - v.p.1).max(0.))
        })
        .collect();
    if lift.iter().any(|&d| d > 0.) {
        let mut next = lift.clone();
        for pass in 0..32 {
            for (i, h) in next.iter_mut().enumerate() {
                let u = i % STRIDE;
                let v = i / STRIDE;
                let left = lift[i - usize::from(u > 0)];
                let right = lift[i + usize::from(u < COLS)];
                let tip = lift[i - STRIDE * usize::from(v > 0)];
                let stem = lift[i + STRIDE * usize::from(v + 1 < ROWS)];
                *h = if pass < 2 {
                    lift[i].max(left).max(right).max(tip).max(stem)
                } else {
                    lift[i].max(0.25 * (left + right + tip + stem) - 0.000015)
                };
            }
            std::mem::swap(&mut next, &mut lift);
        }
        for (v, h) in points.iter_mut().zip(lift) {
            v.p.1 += h;
        }
    }
    // Compute lighting from the draped blade, including the turned edges.
    for j in 0..ROWS {
        for i in 0..=COLS {
            let at = |x: usize, y: usize| points[x + y * STRIDE].p;
            let across = at((i + 1).min(COLS), j) - at(i.saturating_sub(1), j);
            let down = at(i, (j + 1).min(ROWS - 1)) - at(i, j.saturating_sub(1));
            // Use millimetres here: near the tip the triangle areas in
            // square metres fall below the vector normalization threshold.
            points[i + j * STRIDE].n = (down * 1000.).cross(across * 1000.).unit();
        }
    }
}

pub(super) fn build(m: &mut Mesh, stones: &Stones, rng: &mut Rng) {
    for (x, z, image, curve, curl) in [
        (-3.16, 0.92, 0, 0.045, 0.92),
        (-3.12, -0.41, 2, -0.058, 0.76),
        (-3.86, 0.26, 1, -0.030, 1.15),
        (0.71, 1.8, 1, 0.062, 0.58),
        (2., -5., 2, 0.047, 0.72),
        (1.5, -4.62, 0, -0.064, 0.64),
    ] {
        let (s, c) = rng.range(0., TAU).sin_cos();
        let along = V(c, 0., s);
        let side = along.cross(V::UP);
        let length = rng.range(0.043, 0.083);
        let tone = rng.range(0.72, 1.22);
        let skin = Mat::Litter.skin(V(1., 1., 1.) * (0.54 + 0.46 * tone));
        let start = m.vertices.len();
        let phase = TAU * tone;
        m.grid(COLS, ROWS - 1, |i, j| {
            let y = (24 + j * 5) as f32;
            // Keep the petiole continuous with the blade.
            let t = (930. - y) / 906.;
            let (left, right) = outline::EDGES[image][j];
            let u = i as f32 / COLS as f32;
            let width = (right - left) as f32;
            let px = left as f32 + u * width;
            let offset = (px - [258., 245., 243.][image]) / 906.;
            let bend = curve * (PI * t).sin();
            let cross = offset * (0.97 + 0.12 * (phase + 4. * t).sin());
            let p = V(x, 0., z) + (along * t + side * (cross + bend)) * length;
            let edge = (4. * offset).abs();
            let fold = edge * (0.043 + 0.022 * (phase + 9. * t).sin());
            let ripple = 0.016 * edge * edge * (1. + (t * 31. + offset * 5. + phase).sin());
            let tip = 0.057 * t.max(0.).powi(9);
            let stalk = 0.043 * (-t / 0.08).max(0.).powi(2);
            let h = height(p.0, p.2) + 0.00032 + length * curl * (fold + ripple + tip + stalk);
            // Stay inside the scanned margin when sampling the colour.
            let texel = px + (0.5 - u) * width.min(10.);
            skin.v(
                V(p.0, h, p.2),
                V::UP,
                (image as f32 * 512. + texel + 0.5) / 1536.,
                (y + 0.5) / 1024.,
                0.,
            )
        });
        settle(&mut m.vertices[start..], stones);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submerged_blades_follow_the_bed_and_clear_the_gravel() {
        let mut m = Mesh::default();
        let stones = super::super::drift(&mut m);
        let leaves: Vec<_> = m
            .vertices
            .iter()
            .filter(|v| v.material == Mat::Litter.raw())
            .collect();
        assert_eq!(leaves.len(), 6 * STRIDE * ROWS);
        let mut spans_stone = 0;
        for blade in leaves.chunks_exact(STRIDE * ROWS) {
            let mut nearest = f32::INFINITY;
            let mut stone = false;
            for v in blade {
                let p = v.p;
                assert!(p.1 < 0. && v.n.1 > 0. && (v.n.len() - 1.).abs() < 0.0001);
                let bed = height(p.0, p.2);
                let top = stones.top(p).unwrap_or(bed).max(bed);
                stone |= top > bed + 0.001;
                nearest = nearest.min(p.1 - top);
            }
            assert!((0.0..0.0006).contains(&nearest), "leaf clearance {nearest}");
            spans_stone += usize::from(stone);
        }
        assert!(spans_stone >= 2);
    }
}
