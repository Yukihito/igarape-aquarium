pub(crate) use angel::Angels;
pub(crate) use behaviour::Tetras;
mod angel;
mod angelfish_fins;
mod behaviour;
mod face;
mod fins;
mod gaze;
mod pectoral;

use crate::{
    math::{Rng, V},
    mesh::{Mesh, Pose, Skin},
    population::{ANGELS, CARDINAL, RUMMY, School},
};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Cardinal,
    Rummy,
    Angel,
}
#[derive(Clone, Copy)]
struct Fish {
    kind: Species,
    offset: V,
    scale: f32,
    phase: f32,
    boldness: f32,
}
pub struct Shoal {
    fish: Vec<Fish>,
    groups: [std::ops::Range<usize>; Species::ALL.len()],
}

fn flank(t: f32, kind: Species) -> (f32, f32, f32) {
    let s = (PI * t).sin().max(0.);
    let shoulder = 1. - 0.45 * (1. - t).powi(2);
    let belly = if kind == Species::Angel { 0.39 } else { 0.135 };
    let h = (0.024 * (1. - t) + belly * s.powf(0.72) * shoulder) * (0.77 + 0.27 * t);
    let w = (0.015 * (1. - t) + if kind == Species::Angel { 0.14 } else { 0.096 } * s.powf(0.66))
        * shoulder;
    let mid = 0.026 * s + (if kind == Species::Angel { 0.055 } else { 0.0 }) * (t - 0.5);
    // Leave room for the dark caudal patch above and below the midline.
    if kind == Species::Rummy {
        let stem = (1. - t / 0.14).max(0.).powi(2);
        return (h + 0.018 * stem, w + 0.004 * stem, mid);
    }
    (h, w, mid)
}

impl Fish {
    fn pigment(self) -> f32 {
        if self.kind == Species::Angel {
            0.94 + 0.067 * (self.phase + 0.53).sin()
        } else {
            0.94 + 0.07 * self.phase.sin()
        }
    }

    fn model(self, mesh: &mut Mesh, id: usize) {
        let skin = Skin {
            mat: self.kind.material(),
            animal: id as i16,
            tint: V(self.pigment(), 1., 1.),
        };
        face::body_and_eyes(mesh, self.kind, skin);
        if self.kind == Species::Angel {
            angelfish_fins::pelvic(mesh, id, self.phase);
        }
    }
    fn breathing(self, t: f32) -> [f32; 4] {
        // Animation rates in cycles per second. The two valves follow one
        // oscillator, independent of the tail beat and camera selection.
        let (rate, jaw, gill) = match self.kind {
            Species::Cardinal => (1.23, 0.009, 0.008),
            Species::Rummy => (1.38, 0.008, 0.007),
            Species::Angel => (0.90, 0.016, 0.014),
        };
        let rate = rate * (1. + 0.075 * (self.phase * 2.31).sin());
        let phase = TAU * t * rate + self.phase + 0.13 * (t * 0.74 + self.phase).sin();
        let opening = |angle: f32| (0.5 - 0.5 * angle.cos()).powi(2);
        [
            jaw * opening(phase),
            gill * opening(phase - TAU * 0.30),
            0.,
            0.,
        ]
    }
}
impl Species {
    pub const ALL: [Self; 3] = [Self::Cardinal, Self::Rummy, Self::Angel];

    fn material(self) -> u8 {
        match self {
            Self::Cardinal => 5,
            Self::Rummy => 6,
            Self::Angel => 7,
        }
    }

    pub fn from_key(key: u32) -> Option<Self> {
        Self::ALL.get(key.checked_sub(1)? as usize).copied()
    }
}

impl Fish {
    fn tetra(kind: Species, rng: &mut Rng) -> Self {
        Self {
            kind,
            offset: V(
                rng.range(-0.22, 0.22),
                rng.range(-0.47, 0.47),
                rng.range(-0.62, 0.62),
            ),
            scale: rng.range(0.42, 0.55),
            phase: rng.f() * TAU,
            boldness: rng.f(),
        }
    }
}

impl Shoal {
    pub fn group(&self, kind: Species) -> std::ops::Range<usize> {
        self.groups[kind as usize].clone()
    }

    pub fn new(mesh: &mut Mesh) -> Self {
        let mut fish = Vec::new();
        let groups = Species::ALL.map(|kind| {
            let first = fish.len();
            let mut school = |plan: &School| {
                let mut rng = Rng::new(plan.appearance_seed);
                fish.extend((0..plan.count).map(|_| Fish::tetra(kind, &mut rng)));
            };
            match kind {
                Species::Cardinal => school(&CARDINAL),
                Species::Rummy => school(&RUMMY),
                Species::Angel => fish.extend(ANGELS.iter().map(|profile| Fish {
                    kind,
                    offset: V::default(),
                    scale: profile.scale,
                    phase: profile.phase,
                    boldness: 0.,
                })),
            }
            first..fish.len()
        });
        for (id, f) in fish.iter().enumerate() {
            f.model(mesh, id);
        }
        Self { fish, groups }
    }

    pub(crate) fn build_translucent_fins(&self, mesh: &mut Mesh) {
        for (id, fish) in self.fish.iter().enumerate() {
            pectoral::build(mesh, id, *fish);
            fins::build(mesh, id, *fish);
        }
    }

    pub fn swimmers(&self) -> (Angels, Tetras) {
        let angels = Angels::new();
        let schools = Species::ALL
            .into_iter()
            .filter(|&kind| kind != Species::Angel)
            .map(|kind| (kind, &self.fish[self.group(kind)]));
        let tetras = Tetras::new(schools, &angels.passages());
        (angels, tetras)
    }

    pub fn len(&self) -> usize {
        self.fish.len()
    }

    pub fn sample(&self, t: f64, blend: f32, tetras: &Tetras, angels: &Angels, out: &mut [Pose]) {
        let range = self.group(Species::Angel);
        tetras.sample(t, blend, self, out);
        angels.sample(t, blend, &self.fish[range.clone()], &mut out[range]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translucent_tail_roots_stay_inside_each_peduncle() {
        let shoal = Shoal::new(&mut Mesh::default());
        let mut fins = Mesh::default();
        shoal.build_translucent_fins(&mut fins);
        let mut rooted = vec![false; shoal.len()];
        for v in fins.vertices.iter().filter(|v| v.tint.1 == 1.) {
            let id = v.animal as usize;
            let kind = shoal.fish[id].kind;
            if v.uv[1] == 0. {
                let station = v.p.0 + 0.51;
                assert!((0.0..0.14).contains(&station));
                let (h, w, mid) = flank(station, kind);
                assert!(((v.p.1 - mid) / h).powi(2) + (v.p.2 / w).powi(2) < 1.);
                rooted[id] = true;
            }
        }
        assert!(rooted.into_iter().all(|r| r));
    }

    #[test]
    fn gill_peak_follows_the_jaw_at_each_fishs_own_period() {
        let shoal = Shoal::new(&mut Mesh::default());
        let mut mean_periods = Vec::new();
        for kind in Species::ALL {
            let mut periods = Vec::new();
            for fish in &shoal.fish[shoal.group(kind)] {
                let mut jaw = Vec::new();
                let mut gill = Vec::new();
                let samples: Vec<_> = (0..480).map(|i| fish.breathing(i as f32 / 120.)).collect();
                for (i, window) in samples.windows(3).enumerate() {
                    for (channel, peaks) in [(0, &mut jaw), (1, &mut gill)] {
                        if window[1][channel] > window[0][channel]
                            && window[1][channel] >= window[2][channel]
                        {
                            peaks.push(i + 1);
                        }
                    }
                }
                let period = (jaw[1] - jaw[0]) as f32;
                let next_gill = *gill.iter().find(|&&i| i > jaw[0]).unwrap();
                let lag = (next_gill - jaw[0]) as f32 / period;
                assert!((0.24..0.36).contains(&lag));
                periods.push(period);
            }
            assert!(periods.iter().any(|p| *p != periods[0]));
            mean_periods.push(periods.iter().sum::<f32>() / periods.len() as f32);
        }
        assert!(mean_periods[1] < mean_periods[0] && mean_periods[0] < mean_periods[2]);
    }
}
