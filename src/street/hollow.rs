//! Scars in the flooded paving. Positive inset is the exposed road base.
//! Keep the same deep turning space and submerged shelf for each swimmer.
use super::{Ground, Mesh, Rng, TAU, V, ease, ground, noise, pebble};

#[derive(Clone, Copy)]
enum Wear {
    Split,
    Worn,
    Inlet,
}

// Each flooded stretch has a worn hollow and an unbroken shallow shelf.
// Lengths are in metres, with the shelf extending towards positive Z.
#[derive(Clone, Copy)]
pub struct Hollow {
    wear: Wear,
    pub x: f32,
    pub z: f32,
    pub width: f32,
    pub length: f32,
    pub shelf: f32,
    pub(crate) depth: f32,
}

pub const HOLLOWS: [Hollow; 3] = [
    Hollow {
        wear: Wear::Split,
        x: -3.20,
        z: -0.43,
        width: 0.51,
        length: 0.73,
        shelf: 1.57,
        depth: 0.25,
    },
    Hollow {
        wear: Wear::Worn,
        x: 0.40,
        z: 1.94,
        width: 0.87,
        length: 1.08,
        shelf: 2.08,
        depth: 0.29,
    },
    Hollow {
        wear: Wear::Inlet,
        x: 1.63,
        z: -4.68,
        width: 1.06,
        length: 1.27,
        shelf: 2.49,
        depth: 0.32,
    },
];

// A fracture runs through the first hollow and out on either side.
// Pass the signed distance to Metal so a hairline can survive the 27.5 mm grid.
pub(super) fn split(x: f32, z: f32) -> f32 {
    let dx = x - HOLLOWS[0].x;
    let dz = z - HOLLOWS[0].z;
    let seam = dz + 0.37 * dx + 0.31 * dx.abs() - 0.23;
    if seam.abs() > 0.15 {
        return seam;
    }
    let grit = 0.037 * noise(x * 6., z * 6.) + 0.013 * noise(x * 18., z * 18.);
    seam + grit * ease((0.15 - seam.abs()) / 0.07)
}

impl Hollow {
    pub(crate) fn inset(self, x: f32, z: f32) -> f32 {
        let u = (x - self.x) / self.width;
        let v = (z - self.z) / self.length;
        let d2 = u * u + v * v;
        if d2 > 4.84 {
            return -1.;
        }
        let d = d2.sqrt();
        let scar = match self.wear {
            Wear::Split => {
                // Two slabs broke along different planes, leaving a short
                // tooth in the west wall and a bite out of the opposite one.
                let upper = (1.08 + v - 0.12 * u)
                    .min(1.02 + u + 0.27 * v)
                    .min(0.97 - u - 0.16 * v)
                    .min(0.99 - v - 0.19 * u);
                let seam = split(x, z).abs() / self.width;
                upper
                    .min(0.925 + u + 0.72 * seam)
                    .max((1.31 - u - 1.24 * seam).min(u - 0.56))
                    .min(1.26 - 0.81 * v + 0.55 * u)
                    .min(1.29 + 0.65 * v + 0.58 * u)
                    .min(1.26 + 0.69 * v - 0.71 * u)
            }
            Wear::Worn => {
                // A patch of road remains between the wide upstream bowl
                // and a smaller slump towards the shallows.
                let head =
                    1. - ((u - 0.10 + 0.24 * v).powi(2) * 0.78 + (v + 0.13).powi(2) * 1.16).sqrt();
                let slump = 0.72 - ((u + 0.53).powi(2) + (v - 0.58).powi(2) * 1.42).sqrt();
                head.max(slump).max(0.90 - d)
            }
            Wear::Inlet => {
                // The weak course runs obliquely back towards the lost kerb.
                let trench = (1.46 - u)
                    .min(u - 0.29)
                    .min(0.32 - (v + 0.34 * u).abs() + 0.16 * (1. - u));
                let bowl = 1. - ((u + 0.14 + 0.22 * v).powi(2) + (v - 0.08).powi(2) * 0.86).sqrt();
                bowl.max(trench).max(0.92 - d)
            }
        };
        // Slumped sand buries the small teeth of the fracture first.
        let soft = self.fill(u, v, noise(x * 3.3, z * 3.3));
        let broken = (0.135 - 0.066 * soft) * noise(3.1 * x, 3.1 * z)
            + (1. - 0.90 * soft)
                * (0.062 * noise(11. * x, 11. * z) + 0.035 * noise(30. * x, 30. * z));
        self.width * (scar + broken * ease((d - 0.53) * 3.1))
    }

    fn fill(self, u: f32, v: f32, patches: f32) -> f32 {
        match self.wear {
            Wear::Split => 0.64 * ease((v - 0.61 - 0.47 * u + 0.25 * patches) / 0.68),
            Wear::Worn => ease((0.38 + 0.63 * v - 0.44 * u + 0.28 * patches) / 0.82),
            Wear::Inlet => ease((u - 0.35 - 0.20 * v + 0.27 * patches) / 0.88),
        }
    }

    // A sediment fan spreads as it enters the deeper water, leaving
    // separate streaks across the old shoulder and its submerged paint.
    fn fan(x: f32, z: f32) -> f32 {
        if !(1.85..4.5).contains(&x) || (z + 5.25).abs() > 1.55 {
            return 0.;
        }
        let upstream = ease((x - 1.85) / 1.07);
        // Meet the breach in the kerb between the two surviving ends.
        let distance = z + 5.20 + 0.06 * (x - 3.) + 0.12 * noise(x * 2.1, z * 1.7);
        let width = 0.31 + 0.24 * ease((4.35 - x) / 2.) + 0.12 * noise(3. * x, 6. * z);
        let channels = 0.71 + 0.29 * noise(2.3 * x, 11. * distance);
        ease((width - distance.abs()) / 0.24) * upstream * channels
    }

    pub(super) fn erode(self, x: f32, z: f32, h: f32, rough: f32, inset: f32) -> Ground {
        let mut g = Ground {
            y: h,
            inset,
            drop: 0.,
            silt: 0.,
        };
        let fan = Self::fan(x, z);
        if inset < -0.27 && fan == 0. {
            return g;
        }
        let u = (x - self.x) / self.width;
        let v = (z - self.z) / self.length;
        let patches = noise(x * 3.3, z * 3.3);
        let fill = self.fill(u, v, patches);
        let reach = 0.056 + 0.144 * fill + 0.055 * patches;
        g.silt = fan.max(fill * ease((inset + reach) / 0.17));
        // Keep a short dark break under intact asphalt. Where it has
        // collapsed, a taper of silty sand laps back onto the paving.
        if inset > -0.13 {
            let lip = if matches!(self.wear, Wear::Split) {
                0.076
            } else {
                0.054
            };
            let cut = lip * ease((inset + 0.019) / 0.054);
            let bed = -self.depth + rough * 0.42 + 0.009 * noise(4.8 * x, 4.8 * z);
            let face = h - cut + (bed - h + cut) * ease((inset - 0.016) / 0.184);
            let slope = h + (bed - h) * ease((inset + 0.13) / 0.47);
            g.y = face + (slope - face) * fill;
        }
        g.drop = h - g.y;
        // The shallow runnel continues past the fracture, leaving
        // the white paint visible under a skim of finer grains.
        g.y -= fan * (0.010 + 0.004 * patches) * ease((0.20 - inset) / 0.25);
        g
    }

    pub(super) fn scatter(self, m: &mut Mesh) {
        let mut rng = Rng::new(match self.wear {
            Wear::Split => 1143,
            Wear::Worn => 0x018a_2707,
            Wear::Inlet => 0x0912_2165,
        });
        // Sample by area. Loose chips gather in pockets below the lip
        // and along the inlet, with only fine grit reaching the middle.
        let mut large: Vec<(f32, f32, f32)> = Vec::new();
        let mut scatter = |x: f32, z: f32, rng: &mut Rng| {
            let g = ground(x, z);
            let fan = Self::fan(x, z);
            if g.inset < 0.018 && fan < 0.15 {
                return;
            }
            let rim = ease((g.inset - 0.018) / 0.05) * ease((0.31 - g.inset) / 0.19);
            let patch =
                ease((noise(x * 4.8, z * 4.8) + 0.64 * noise(x * 11., z * 11.) + 0.36) / 0.94);
            let loose = rim * (1. - 0.91 * g.silt);
            let shingle = patch * (loose + fan * 0.88).min(1.);
            let density = 0.15 + 0.17 * loose + 0.63 * shingle;
            if rng.f() > density {
                return;
            }
            let size =
                0.003 + rng.f() * 0.006 + (0.009 * loose + 0.026 * shingle) * rng.f().powi(2);
            let color = V(0.495, 0.433, 0.34).lerp(V(0.34, 0.33, 0.31), loose * rng.f())
                * rng.range(0.62, 1.33);
            let tilt = rng.range(-0.44, 0.44);
            let axis = rng.range(0., TAU);
            if size > 0.011 {
                if large.iter().any(|&(a, b, r)| {
                    (x - a).powi(2) + (z - b).powi(2) < (1.12 * (r + size)).powi(2)
                }) {
                    return;
                }
                large.push((x, z, size));
            }
            pebble(m, x, z, size, color, tilt, axis);
        };
        for _ in 0..(4150. * self.width * self.length) as usize {
            let x = self.x + self.width * rng.range(-1.46, 1.61);
            let z = self.z + self.length * rng.range(-1.42, 1.41);
            scatter(x, z, &mut rng);
        }
        if matches!(self.wear, Wear::Inlet) {
            for _ in 0..760 {
                let x = rng.range(2.14, 4.36);
                let z = rng.range(-6.1, -4.6);
                if Self::fan(x, z) > 0.15 {
                    scatter(x, z, &mut rng);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::{EDGE, STEP, height};

    #[test]
    fn only_the_inlet_carries_silt_across_the_east_stripe() {
        for i in 0..=42 {
            let x = EDGE - 0.05 * i as f32;
            let mut strongest = 0f32;
            for j in -12..=12 {
                let z = -5.26 + 0.025 * j as f32;
                let silt = Hollow::fan(x, z);
                if silt > 0.1 {
                    assert!(height(x, z) < 0.);
                }
                strongest = strongest.max(silt);
            }
            assert!(strongest > 0.12, "gap at {x}");
        }
        assert_eq!(ground(3.22, -3.5).silt, 0.);
    }

    #[test]
    fn the_worn_bank_is_gentler_than_the_split_in_the_paint() {
        let relief = |x: f32, z: f32| {
            let profile: Vec<_> = (-12..=12).map(|i| height(x, z + STEP * i as f32)).collect();
            profile
                .windows(2)
                .map(|q| (q[0] - q[1]).abs())
                .fold(0f32, f32::max)
        };
        let [split, worn, _] = HOLLOWS;
        let ledge = relief(split.x, split.z - split.length);
        let bank = relief(worn.x - 0.39, worn.z + worn.length);
        assert!(
            ledge > 0.025 && bank < ledge * 0.8,
            "ledge {ledge}, bank {bank}"
        );
    }
}
