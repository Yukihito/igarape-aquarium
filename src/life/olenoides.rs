//! Olenoides serratus. Coordinates are millimetres above a flat bed, head +X.
//! The thoracic articulations and the fused tail deliberately use different
//! surfaces. See docs/olenoides.md for fossil constraints vs reconstruction.
use super::{Mesh, Pose, Skin, TAU, V, four, gait::ease, part};
use crate::scene::Material as Mat;
mod behavior;
mod forage;
mod limbs;
mod shell;
mod thorax;
mod tracks;
mod walk;
pub(super) use forage::Walker;
pub(super) use tracks::Tracks;
pub(super) use walk::{Bed, place};
pub use walk::{Mount, mounted};
const _: () =
    assert!(super::CRAWLERS.len() == crate::abi::CRAWLERS && limbs::PAIRS * 2 == crate::abi::TIPS);

pub(super) fn build(m: &mut Mesh, id: usize, exhibit: bool) {
    let skin = part(id, Mat::Trilobite, V(0.317, 0.301, 0.249));
    shell::build(m, skin, exhibit);
    limbs::build(m, skin, exhibit);
}

const TAIL: usize = thorax::COUNT + 1;
const _: () = assert!(TAIL + 1 == crate::abi::PLATE_COUNT);

// Leg and gill slots are paired. The two front and two rear probes
// attach to the head and pygidium respectively.
pub(crate) fn limb_plate(slot: usize) -> usize {
    use crate::abi::TIPS;
    if slot < 2 * TIPS {
        limbs::plate((slot % TIPS) / 2)
    } else if slot < 2 * TIPS + 2 {
        0
    } else {
        TAIL
    }
}

fn bind(m: &mut Mesh, start: usize, plate: usize) {
    for v in &mut m.vertices[start..] {
        v.jaw_gill = [plate as f32, 0.];
    }
}

fn bind_lining(m: &mut Mesh, start: usize) {
    for v in &mut m.vertices[start..] {
        let u = (0.5 + (thorax::hinge(0).0 - v.p.0 * 1000.) / thorax::PITCH).clamp(0., TAIL as f32);
        v.jaw_gill = [u.floor(), u.fract()];
    }
}

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}

// The trilobite shell material also covers the mouth, lining and leg bases (U <= 1).
// On a mineralised plate U starts at 2 and measures mm in from the rim.
fn plate_u(inset: f32) -> f32 {
    2. + inset.clamp(0., 4.)
}

// Swept tubes, with a shared frame at every change in taper. The caller
// supplies radius, tint multiplier and skinning weight along the centreline.
fn tube(
    m: &mut Mesh,
    skin: Skin,
    rings: usize,
    sides: usize,
    slot: f32,
    sample: impl Fn(f32) -> (V, f32, f32, f32),
) {
    let mut axis = V(1., 0., 0.);
    let mut point = V::default();
    let mut tangent = V::default();
    let mut r = 0.;
    let mut tone = 0.;
    let mut weight = 0.;
    let mut slope = 0.;
    let start = m.vertices.len() as u32;
    m.grid(sides, rings, |i, j| {
        let t = j as f32 / rings as f32;
        if i == 0 {
            (point, r, tone, weight) = sample(t);
            let (a, ra, ..) = sample((t - 0.005).max(0.));
            let (b, rb, ..) = sample((t + 0.005).min(1.));
            tangent = (b - a).unit();
            slope = (rb - ra) / (b - a).len().max(0.0001);
            if j == 0 {
                axis = if tangent.1.abs() < 0.94 {
                    V::UP
                } else {
                    V(1., 0., 0.)
                };
            }
            axis = (axis - tangent * tangent.dot(axis)).unit();
        }
        let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
        let n = axis * c + tangent.cross(axis) * s;
        let mut v = skin.v(
            (point + n * r) * 0.001,
            (n - tangent * slope).unit(),
            slot,
            weight,
            t,
        );
        v.tint = v.tint * tone;
        v
    });
    // Close the exposed end of each article, including the fine claws.
    for base in [start, start + (rings * (sides + 1)) as u32] {
        for i in 1..sides as u32 - 1 {
            m.indices.extend_from_slice(&[base, base + i, base + i + 1]);
        }
    }
}
