//! Surface waves in clean freshwater at 25 °C. Calibrate the 22-unit tank to
//! 1.50 m across (a typical cardinal is then about 37 mm including its tail).
use crate::abi::{SPLASHES, WAVE_COUNT, Waves};
use std::f64::consts::TAU;

const METRES_PER_UNIT: f64 = 1.50 / 22.;
const GRAVITY: f64 = 9.80665;
const TENSION_OVER_DENSITY: f64 = 0.07197 / 997.05;

// Wavelength (mm), heading (degrees from +Z toward +X), amplitude (mm),
// initial phase (rad). The return flow fans out from the back of the tank.
// Keep the short cross-waves low: their steep slopes move the reflections most.
const TRAINS: [[f64; 4]; WAVE_COUNT] = [
    [146., 9., 0.245, 1.2],
    [119., -16., 0.191, 4.8],
    [91., 26., 0.119, 2.4],
    [76., -5., 0.083, 0.3],
    [64., -54., 0.055, 5.7],
    [53., 34., 0.032, 3.1],
    [45., 69., 0.026, 0.8],
    [38., -23., 0.014, 3.9],
];

// At 35 cm depth even the longest wave has kh > 14, so tanh(kh) ≈ 1.
// Return wave number (rad/m) and angular frequency (rad/s).
fn dispersion(wavelength_mm: f64) -> (f64, f64) {
    let k = TAU * 1000. / wavelength_mm;
    let omega = (k * (GRAVITY + TENSION_OVER_DENSITY * k * k)).sqrt();
    (k, omega)
}

pub fn sample(time: f64, splashes: [[f32; 4]; SPLASHES]) -> Waves {
    let trains = TRAINS.map(|[length, angle, amplitude, initial]| {
        let (k, omega) = dispersion(length);
        let (x, z) = angle.to_radians().sin_cos();
        // Reduce in double precision before handing the phase to Metal.
        // A paused frame or replay evaluates exactly the same point in time.
        [
            (k * METRES_PER_UNIT * x) as f32,
            (k * METRES_PER_UNIT * z) as f32,
            (initial - omega * time).rem_euclid(TAU) as f32,
            (k * amplitude / 1000.) as f32,
        ]
    });
    // Each impact launches a packet. Its envelope travels at dω/dk,
    // while each crest travels at ω/k.
    let (k, omega) = dispersion(27.);
    let group = (GRAVITY + 3. * TENSION_OVER_DENSITY * k * k) / (2. * omega);
    Waves {
        trains,
        ring: [
            (k * METRES_PER_UNIT) as f32,
            omega as f32,
            (group / METRES_PER_UNIT) as f32,
            0.,
        ],
        splashes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: f64) -> Waves {
        sample(t, [[0.; 4]; SPLASHES])
    }

    #[test]
    fn crests_advance_towards_the_front_on_the_simulation_clock() {
        for time in [0., 1.75, 86_400.] {
            let a = at(time);
            let b = at(time + 1. / 60.);
            assert_eq!(a, at(time));
            let mut forward = 0.;
            let mut total = 0.;
            for ([x, z, phase, slope], next) in a.trains.into_iter().zip(b.trains) {
                let k = x.hypot(z);
                let delta = (phase - next[2]).rem_euclid(std::f32::consts::TAU);
                let speed = delta * 60. / k * METRES_PER_UNIT as f32;
                assert!((0.26..0.49).contains(&speed));
                total += slope * slope;
                forward += z / k * slope * slope;
            }
            assert!(forward / total > 0.85);
            // The 146 mm crest crosses 48 cm per second along its heading.
            let [x, z, p, _] = a.trains[0];
            let advance = (p - b.trains[0][2]).rem_euclid(std::f32::consts::TAU);
            assert!((advance * 60. / x.hypot(z) * METRES_PER_UNIT as f32 - 0.481).abs() < 0.001);
        }
    }

    #[test]
    fn capillary_minimum_and_impact_packet_have_distinct_speeds() {
        let (k, omega) = dispersion(17.);
        assert!((omega / k - 0.231).abs() < 0.001);
        let [k, omega, group, _] = at(0.).ring;
        assert!((omega / k * METRES_PER_UNIT as f32 - 0.243).abs() < 0.001);
        assert!((group * METRES_PER_UNIT as f32 - 0.191).abs() < 0.001);
    }
}
