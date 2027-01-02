// The walkable, flooded stretch is a straight 22 m strip. Beyond it, z is
// distance along the centreline, with the direction of travel towards -Z.
use super::{Mesh, PI, V};

const JOIN: f32 = 11.;
const RADIUS: f32 = 22.;
const TURN: f32 = 1.28;
const RISE: f32 = 2.05;
const CLIMB: f32 = 25.;

#[derive(Clone, Copy)]
pub(super) struct Section {
    z: f32,
    centre: V,
    right: V,
    back: V,
    grade: f32,
}

impl Section {
    pub fn at(z: f32) -> Self {
        let run = (-z - JOIN).max(0.);
        let angle = (run / RADIUS).min(TURN);
        // A tiny difference in yaw is multiplied by the bend radius and
        // again by the offset to each roadside crown. Round the pair once.
        let (s, c) = f64::from(angle).sin_cos();
        let (s, c) = (s as f32, c as f32);
        let right = V(c, 0., s);
        let back = V(-s, 0., c);
        let mut centre = V(0., 0., z);
        let mut grade = 0.;
        if run > 0. {
            // A circular arc followed by a tangent, keeping the road width
            // and the line of the kerbs constant through the bend.
            centre =
                V(RADIUS * (1. - c), 0., -JOIN - RADIUS * s) - back * (run - RADIUS * TURN).max(0.);
        } else if z > JOIN {
            // Ease onto the grade, roll over the crest, then fall out of sight.
            let t = ((z - JOIN) / CLIMB).min(2.) * PI;
            centre.1 = RISE * 0.5 * (1. - t.cos());
            grade = RISE * 0.5 * PI / CLIMB * t.sin();
        }
        Self {
            z,
            centre,
            right,
            back,
            grade,
        }
    }

    pub fn direction(self, v: V) -> V {
        self.right * v.0 + V::UP * v.1 + self.back * v.2
    }

    pub fn point(self, p: V) -> V {
        self.centre + self.direction(V(p.0, p.1, p.2 - self.z))
    }

    pub fn local(self, p: V) -> V {
        let d = p - self.centre;
        V(d.dot(self.right), d.1, self.z + d.dot(self.back))
    }

    pub fn place(self, m: &mut Mesh, start: usize) {
        if self.z.abs() <= JOIN {
            return;
        }
        for v in &mut m.vertices[start..] {
            v.p = self.point(v.p);
            v.n = self.direction(v.n);
        }
    }

    pub fn normal(self, n: V) -> V {
        self.direction(V(n.0, n.1, n.2 - self.grade * n.1)).unit()
    }
}

// Continuous geometry follows the surface. Buildings and poles use a
// single section per object so that walls and shafts stay plumb.
pub(super) fn follow(m: &mut Mesh, start: usize) {
    for v in &mut m.vertices[start..] {
        if v.p.2.abs() > JOIN {
            let section = Section::at(v.p.2);
            v.p = section.point(v.p);
            v.n = section.normal(v.n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_ends_join_the_straight_walk_without_a_step() {
        for z in [-JOIN, -10.5, 0., 10.5, JOIN] {
            let site = Section::at(z);
            let p = V(4.4, 0.035, z);
            assert_eq!(site.point(p), p);
            assert_eq!(site.normal(V::UP), V::UP);
        }
        for side in [-1., 1.] {
            let end = Section::at(side * (JOIN + 0.001));
            assert!(end.centre.0.abs() + end.centre.1.abs() < 1e-5);
            assert!((end.normal(V::UP) - V::UP).len() < 1e-4);
        }
    }

    #[test]
    fn walking_towards_negative_z_turns_right_and_looking_back_faces_uphill() {
        let bend = Section::at(-26.);
        assert!(bend.centre.0 > 4.4 && bend.back.0 < 0.);
        let hill = Section::at(22.);
        let crest = Section::at(JOIN + CLIMB);
        assert!(hill.grade > 0. && hill.centre.1 < crest.centre.1);
        assert!(crest.centre.1 > 1.3 && Section::at(50.).grade < 0.);
        for site in [bend, hill, crest, Section::at(-50.)] {
            let left = site.point(V(-4.4, 0., site.z));
            let right = site.point(V(4.4, 0., site.z));
            assert!(((right - left).len() - 8.8).abs() < 1e-5);
            assert_eq!(site.direction(V::UP), V::UP);
        }
    }
}
