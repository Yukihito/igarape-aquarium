//! Clearance uses swept bounds. For shelter, test the actual resting surfaces
//! instead, so the gap between two blades still admits a line of sight.
use super::{CELLS, V, WIDTH, cell};

struct Face {
    a: V,
    ab: V,
    ac: V,
}

impl Face {
    // Two-sided segment/triangle intersection. Leaves are thin sheets.
    fn screens(&self, from: V, delta: V) -> bool {
        let h = delta.cross(self.ac);
        let det = self.ab.dot(h);
        if det.abs() < 1e-9 {
            return false;
        }
        let s = from - self.a;
        let u = s.dot(h) / det;
        if !(0.0..=1.0).contains(&u) {
            return false;
        }
        let q = s.cross(self.ab);
        let v = delta.dot(q) / det;
        let t = self.ac.dot(q) / det;
        v >= 0. && u + v <= 1. && t > 0. && t < 1.
    }
}

pub(super) struct Cover {
    faces: Vec<Face>,
    bins: Vec<Vec<usize>>,
}

impl Cover {
    pub fn new() -> Self {
        Self {
            faces: Vec::new(),
            bins: vec![Vec::new(); CELLS],
        }
    }

    pub fn face(&mut self, [a, b, c]: [V; 3]) -> usize {
        let index = self.faces.len();
        self.faces.push(Face {
            a,
            ab: b - a,
            ac: c - a,
        });
        index
    }

    pub fn register(&mut self, i: usize, face: usize) {
        self.bins[i].push(face);
    }

    pub(super) fn screened(&self, from: V, delta: V) -> bool {
        let (Some(a), Some(b)) = (cell(from), cell(from + delta)) else {
            return false;
        };
        let (x0, x1) = (a % WIDTH, b % WIDTH);
        for z in a.min(b) / WIDTH..=a.max(b) / WIDTH {
            for x in x0.min(x1)..=x0.max(x1) {
                if self.bins[z * WIDTH + x]
                    .iter()
                    .any(|&f| self.faces[f].screens(from, delta))
                {
                    return true;
                }
            }
        }
        false
    }

    // Sample both sides of the tail, thorax and head. A single pointed tip
    // over the centre shouldn't count as a roof over the whole shrimp.
    pub fn fractions(&self, body: V, heading: V, room: f32, rival: V) -> (f32, f32) {
        let side = heading.cross(V::UP) * (room * 0.12);
        let mut roof = 0;
        let mut hidden = 0;
        for offset in [-0.52, -0.10, 0.32] {
            for across in [side, -side] {
                let p = body + heading * (offset * room) + across;
                roof += self.screened(p, V::UP * 0.88) as u8;
                // Only credit nearby shelter, even for a fish high in the water.
                let sight = rival - p;
                hidden += self.screened(p, sight * (1.25 / sight.len().max(1.25))) as u8;
            }
        }
        (roof as f32 / 6., hidden as f32 / 6.)
    }
}
