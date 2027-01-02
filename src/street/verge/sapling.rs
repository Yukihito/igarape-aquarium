//! A roadside sapling has one woody skeleton. Emit its curved leaf fans
//! later, in the alpha-tested pass, keeping every fork in the same wind.
use super::{Mesh, Rng, Spray, TAU, V, broadleaf_uv, crown, rod, wind_anchor};
use crate::scene::Material as Mat;

pub(super) struct Fan {
    root: V,
    shoot: V,
    across: V,
    curl: V,
    tint: V,
    variant: u8,
    flip: bool,
    base: V,
}

impl Fan {
    pub(super) fn draw(self, m: &mut Mesh, canopy: &mut super::skylight::Canopy) {
        let start = m.vertices.len();
        let skin = Mat::Sprig.skin(self.tint);
        let anchor = wind_anchor(self.base);
        // Fold both wings about the shoot and let the tips arch out
        // of its plane. Keep the first few cm embedded in the woody stem.
        m.patch(2, 2, |u, v| {
            let x = u - 0.5;
            let p = self.root
                + self.shoot * v
                + self.across * x
                + self.curl * (x.abs() * (0.42 + v) + v * (1. - v));
            let n = (self.shoot.unit() + V::UP * 0.8 + self.across.unit() * x).unit();
            let (s, t) = broadleaf_uv(self.variant, if self.flip { 1. - u } else { u }, v);
            // Sprig uses a 30 mm wind response, Twig and CrownLeaf 26 mm.
            let mut a = skin.v(p, n, s, t, sway(self.base, p) * (26. / 30.));
            a.jaw_gill = anchor;
            a
        });
        let road = super::route::Section::at(self.base.2);
        road.place(m, start);
        canopy.fan(
            road.point(self.root + self.shoot * 0.56 + self.curl * 0.25),
            self.across.len(),
            self.shoot.len(),
            start..m.vertices.len(),
        );
    }
}

// Tiny differences in branch angles compound through the petioles and
// the road transform. Round once, after evaluating both trig functions.
fn direction(angle: f32) -> (f32, f32) {
    let (s, c) = f64::from(angle).sin_cos();
    (s as f32, c as f32)
}

fn sway(base: V, p: V) -> f32 {
    (p.1 - base.1).clamp(0., 1.)
}

pub(super) fn grow(m: &mut Mesh, fans: &mut Vec<Fan>, rng: &mut Rng, s: &Spray) {
    let first = m.vertices.len();
    let phase = rng.range(0., TAU);
    let h = s.stem.1;
    let (sn, cs) = direction(phase);
    let side = V(cs, 0., sn);
    let point = |t: f32| s.base + s.stem * t + side * (h * 0.13 * t * (1. - t));
    let bark = Mat::Twig.skin(V(0.32, 0.291, 0.224) * s.tint.1);
    let twig = Mat::Twig.skin(V(0.372, 0.344, 0.216) * s.tint.1);
    // Detail is fixed relative to the entire walk, never the current camera.
    let reach = V(
        s.base.0.abs() - super::EDGE,
        0.,
        (s.base.2.abs() - 11.).max(0.),
    )
    .len();
    // Keep a minimum projected width along the likely sightline. The
    // observer can still see the sides of the fans while walking past.
    let road = super::route::Section::at(s.base.2);
    let eye = V(
        s.base.0.signum() * 1.4,
        1.25,
        (s.base.2 * 0.55).clamp(-7., 7.),
    );
    let toward = (road.local(eye) - s.base - s.stem * 0.58).unit();
    let count = if reach < 12. { 6 } else { 5 };
    let mut prev = s.base;
    let mut radius = 0.014 * h;
    for i in 0..=count {
        let top = i == count;
        let t = if top {
            0.57
        } else {
            0.16 + 0.36 * (i as f32 + rng.f() * 0.55) / count as f32
        };
        let fork = point(t);
        let r = (0.014 - 0.016 * t) * h;
        rod(m, bark, prev, fork, radius, r, 4);
        prev = fork;
        radius = r;

        // Successive nodes grow around the stem. Lower shoots reach
        // sideways for light, upper shoots turn towards the sky.
        let angle = phase + 2.4 * i as f32 + rng.range(-0.31, 0.31);
        let (sn, cs) = direction(angle);
        let radial = V(cs, 0., sn);
        let spread = if top {
            0.07
        } else {
            (0.52 - 0.39 * t) * rng.range(0.79, 1.14)
        };
        let rise = if top { 1.02 } else { t + rng.range(0.39, 0.55) };
        let end = point(rise) + radial * (spread * s.width);
        let shoot = end - fork;
        let joint = fork.lerp(end, 0.36) - V::UP * (0.045 * h);
        rod(m, twig, fork, joint, r * 0.72, h * 0.0038, 3);
        rod(
            m,
            twig,
            joint,
            joint.lerp(end, 0.48),
            h * 0.0038,
            h * 0.0015,
            3,
        );
        let dir = shoot.unit();
        let lateral = radial.cross(V::UP);
        let tangent = (lateral - dir * lateral.dot(dir)).unit();
        let normal = tangent.cross(dir);
        let (sn, cs) = direction(rng.range(-0.84, 0.84));
        let natural = tangent * cs + normal * sn;
        let broad = dir.cross(toward).unit();
        let bias = if top { 1.50 } else { 1.13 };
        let wing = natural + broad * (bias * natural.dot(broad).signum());
        let width = s.width * rng.range(0.43, 0.59);
        let across = wing.unit() * width;
        let root = fork.lerp(joint, 0.49);
        let tint = s.tint * (rng.range(0.89, 1.05) * (0.88 + 0.24 * t));
        let variant = (rng.f() * 4.) as u8;
        fans.push(Fan {
            root,
            shoot: end - root,
            across,
            curl: across.cross(dir) * rng.range(-0.16, 0.16),
            tint,
            variant,
            flip: rng.f() < 0.5,
            base: s.base,
        });
        if top {
            // A fork at the leader fills the crown from a second direction.
            let arm = dir.cross(across).unit();
            let turn = arm.dot(broad).signum() * across.dot(broad).signum();
            let second = point(0.94) + arm * (0.18 * s.width);
            let root = fork.lerp(second, 0.12);
            rod(
                m,
                twig,
                fork,
                fork.lerp(second, 0.52),
                r * 0.61,
                h * 0.0016,
                3,
            );
            fans.push(Fan {
                root,
                shoot: second - root,
                across: across * 0.59 + arm * (width * 0.58 * turn),
                curl: arm * (0.065 * width),
                tint: s.tint * 0.97,
                variant: (variant + 1) % 4,
                flip: sn < 0.,
                base: s.base,
            });
        }
        if reach < 11. && i % 2 == 0 {
            for sign in [-1., 1.] {
                let node = joint.lerp(end, rng.range(0.21, 0.46));
                let aim = (dir * 0.66 + tangent * sign + V::UP * rng.range(-0.52, 0.13)).unit();
                let tip = node + aim * (h * 0.029);
                rod(m, twig, node, tip, 0.0019, 0.0012, 3);
                let tint = V(0.335, 0.485, 0.19) * (s.tint.1 * rng.range(0.86, 1.12));
                let length = h.min(1.25) * rng.range(0.108, 0.165);
                crown::blade(m, rng, tip, aim, length, tint);
            }
        }
    }
    let anchor = wind_anchor(s.base);
    for v in &mut m.vertices[first..] {
        v.jaw_gill = anchor;
        v.motion = sway(s.base, v.p);
    }
    road.place(m, first);
}

#[cfg(test)]
mod tests {
    use super::super::{BROADLEAF, route};
    use super::*;

    #[test]
    fn side_shoots_span_both_axes_and_follow_the_same_root_as_their_leaves() {
        let mut rng = Rng::new(1884);
        for z in [0., -7., -25., 28.] {
            for x in [-9., 11.] {
                let mut m = Mesh::default();
                let mut fans = Vec::new();
                let s = Spray {
                    base: V(x, 0., z),
                    stem: V(-0.21, 1.54, 0.),
                    width: 1.81,
                    tile: BROADLEAF,
                    tint: V(0.75, 0.85, 0.88),
                };
                grow(&mut m, &mut fans, &mut rng, &s);
                assert!(m.vertices.iter().any(|v| v.material == Mat::Twig.raw()));
                assert_eq!(
                    m.vertices
                        .iter()
                        .any(|v| v.material == Mat::CrownLeaf.raw()),
                    z.abs() < 11.
                );
                for axis in [V(1., 0., 0.), V(0., 0., 1.)] {
                    let tips = fans.iter().map(|fan| fan.shoot.dot(axis));
                    assert!(tips.clone().any(|x| x > 0.12));
                    assert!(tips.clone().any(|x| x < -0.12));
                }
                let mut canopy = super::super::skylight::Canopy::default();
                let wood = 0..m.vertices.len();
                for fan in fans {
                    let start = m.vertices.len();
                    fan.draw(&mut m, &mut canopy);
                    let sample = |i: usize| {
                        let [u, v] = m.vertices[i].uv;
                        assert!(u < 0.5 && v > 0.25 && v < 0.5);
                        ((u * 4.) as u8, (v * 8.) as u8)
                    };
                    for i in start..m.vertices.len() {
                        assert_eq!(sample(i), sample(start));
                    }
                }
                canopy.bake_verge(&mut m, wood.clone());
                assert!(m.vertices[wood.clone()].iter().any(|v| v.animal < -1.));
                assert!(m.vertices[wood.end..].iter().any(|v| v.animal < -1.));
                let base = route::Section::at(z).point(s.base);
                for v in &m.vertices {
                    assert_eq!(v.jaw_gill, wind_anchor(s.base));
                    let gain = if v.material == Mat::Sprig.raw() {
                        0.030
                    } else {
                        0.026
                    };
                    assert!((gain * v.motion - 0.026 * sway(base, v.p)).abs() < 1e-7);
                }
            }
        }
    }
}
