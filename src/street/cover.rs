// One iron cover on the dry tongue between the first two puddles.
// Keep the seat level under the full rim, including a grid cell of margin,
// so the paving cannot poke through the recessed parts of the casting.
use super::{Mesh, Skin, TAU, V, WHITE, ease, noise, turn};
use crate::scene::Material as Mat;

const CENTER: V = V(-1.28, 0.018, 6.35);
const ANGLE: f32 = 0.31;
const RIM: f32 = 0.343;
const PATCH: f32 = 0.62;
const IRON: Skin = Skin {
    mat: Mat::Manhole as u8,
    animal: -1,
    tint: WHITE,
};

fn radius(x: f32, z: f32) -> f32 {
    ((x - CENTER.0).powi(2) + (z - CENTER.2).powi(2)).sqrt()
}

pub(super) fn seat(x: f32, z: f32, y: f32) -> f32 {
    let r = radius(x, z);
    y + (CENTER.1 - y) * ease((PATCH - r) / 0.22)
}

pub(super) fn grit_height(x: f32, z: f32, original: f32) -> Option<f32> {
    let r = radius(x, z);
    if r < RIM + 0.01 {
        None
    } else if r < PATCH + 2. * super::STEP {
        Some(super::height(x, z))
    } else {
        Some(original)
    }
}

// Dark tar and a ragged annulus of newer aggregate, baked into the road.
pub(super) fn patch(x: f32, z: f32) -> f32 {
    let d = radius(x, z) - RIM;
    if d > 0.18 {
        return 1.;
    }
    let edge = d + 0.031 * noise(x * 15., z * 15.);
    0.54 + 0.31 * ease((d + 0.01) / 0.037) + 0.15 * ease((edge - 0.066) / 0.063)
}

// Each tread is a short annular sector. Bevel all four edges to catch
// the morning sun and cast a small shadow across the next groove.
fn tread(m: &mut Mesh, r: f32, angle: f32, arc: f32) {
    let (sn, cs) = angle.sin_cos();
    let outward = V(cs, 0., sn);
    let along = V(-sn, 0., cs);
    let half = 0.5 * (arc * r - 0.005);
    let flat = half - 0.002;
    m.grid(6, 4, |i, j| {
        let u = [-half, -flat, -flat * 0.5, 0., flat * 0.5, flat, half][i];
        let v = [-0.014, -0.012, 0., 0.012, 0.014][j];
        let (s, c) = (u / r).sin_cos();
        let radial = outward * c + along * s;
        let rim = i == 0 || i == 6 || j == 0 || j == 4;
        let lip = if rim { 0.001 } else { 0.0048 };
        let p = CENTER + radial * (r + v) + V::UP * lip;
        let slope = [-1.5, -0.19, -0.04, 0., 0.04, 0.19, 1.5][i];
        let roll = [-1.5, -0.23, 0., 0.23, 1.5][j];
        let n = (V::UP + radial * roll + along * slope).unit();
        IRON.v(p, n, 0., 0., 0.)
    });
}

pub(super) fn build(m: &mut Mesh) {
    let start = m.vertices.len();
    // Height and radius of the frame, lid seam, tread bed and centre boss.
    turn(
        m,
        IRON,
        CENTER,
        V::UP,
        &[
            (-0.002, RIM),
            (0.003, RIM - 0.003),
            (0.004, 0.335),
            (0.004, 0.317),
            (0.001, 0.314),
            (0.0005, 0.308),
            (0.004, 0.305),
            (0.0048, 0.292),
            (0.0015, 0.289),
            (0.0015, 0.080),
            (0.0048, 0.077),
            (0.0048, 0.071),
            (0.002, 0.068),
            (0.002, 0.),
        ],
        160,
    );
    for row in 0..6 {
        let count = 18 + row * 6;
        let arc = TAU / count as f32;
        for i in 0..count {
            // Leave opposite pockets for the lifting key.
            if row == 4 && i % (count / 2) == 0 {
                continue;
            }
            let angle = ANGLE + (i as f32 + 0.5 * (row % 2) as f32) * arc;
            tread(m, 0.097 + 0.0345 * row as f32, angle, arc);
        }
    }
    // Metric coordinates in the casting's frame, including the key slots.
    let (sn, cs) = ANGLE.sin_cos();
    for v in &mut m.vertices[start..] {
        let q = v.p - CENTER;
        v.uv = [cs * q.0 + sn * q.2, -sn * q.0 + cs * q.2];
        v.motion = q.1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paving_meets_the_frame_but_stays_below_the_casting() {
        let mut m = Mesh::default();
        build(&mut m);
        let mut embedded = false;
        for v in m.vertices {
            let V(x, y, z) = v.p;
            let road = super::super::height(x, z);
            assert!((road - CENTER.1).abs() < 1e-6);
            if y <= road {
                assert!(radius(x, z) >= RIM - 0.0001);
                embedded = true;
            }
            assert!(grit_height(x, z, road).is_none());
        }
        assert!(embedded);
    }
}
