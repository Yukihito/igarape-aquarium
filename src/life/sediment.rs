//! Sample the load on loose sand at fixed scene times. Each kick stays
//! where it happened, even after a turn, a pause or a change of camera.
use super::{
    Alarms, HOLLOWS, SWIMMERS, Swimmer, V,
    attention::Look,
    gait::{self, ease},
    height,
};
use crate::abi::{Plume, SILT_CAPACITY, SILT_SAMPLES};

const HZ: f32 = 6.;
const _: () = assert!(SILT_SAMPLES * SWIMMERS == SILT_CAPACITY);

// The normal jet comes from a blade moving down relative to the bed.
// Measure the signed sweep over the sample, including the recovery
// stroke and the actual height gained by the trunk.
fn rim(p: &Swimmer, look: Look, u: f32, side: f32) -> f32 {
    let phase = p.phase - p.span * u + p.steering.offset(u, side);
    let cruise = gait::effort(p, u, side) * (phase.sin() + 0.22 * (2. * phase).sin());
    look.launch.rim(u, side, cruise)
}

fn emission(alarms: &Alarms, id: usize, tick: i32) -> Plume {
    let t = tick as f32 / HZ;
    let (p, look) = alarms.pose(id, t);
    let V(x, y, z) = p.center;
    let size = p.size;
    let mut plume = Plume::default();
    // Even a fully loaded flap cannot stir the deep bed from the surface.
    if y > -0.105 || HOLLOWS[id].inset(x, z) < -0.09 {
        return plume;
    }
    let V(a, pitch, b) = p.forward;
    let forward = V(a, 0., b).unit();
    let lateral = forward.cross(V::UP);
    let steering = p.steering;
    let (last, before) = alarms.pose(id, (tick - 1) as f32 / HZ);
    let change = (look.grounded - before.grounded) * HZ;
    let land = change.clamp(0., 1.);
    let lift = (-change).clamp(0., 1.4);
    // A startle can lift the whole belly in a fraction of a second.
    let burst = if look.alert > 0. {
        ease((-change - 1.18) / 1.85)
    } else {
        0.
    };
    // At liftoff the animal can already be several centimetres clear
    // by the end of a sample. Use the lower end of that stroke.
    let low = y.min(last.center.1);
    plume.origin = [x, z, size, 0.];
    plume.axis = [
        forward.0,
        forward.2,
        (tick.rem_euclid(65536) + id as i32 * 65536) as f32,
        burst,
    ];

    for j in 0..4 {
        let side = if j % 2 == 0 { -1. } else { 1. };
        // Beneath the front and rear banks, matching siltVertex.
        let along = if j < 2 { 0.052 } else { -0.059 };
        let span = if j < 2 { 0.064 } else { 0.055 };
        let q = V(x, y, z) + (forward * along + lateral * (span * side)) * size;
        let sand = ease((HOLLOWS[id].inset(q.0, q.2) - 0.065) / 0.12);
        if sand == 0. {
            continue;
        }
        let bed = height(q.0, q.2);
        plume.floor[j] = bed;
        let gap = (low - bed) / size + pitch * along - side * span * steering.bank().sin();
        let u = (0.125 - along) * 3.3;
        let near = 1. - ease((gap - 0.026) / 0.041);
        let reach = 1. - ease((gap - 0.035) / 0.049);
        let load = if look.alert > 0. {
            // A startled launch displaces water with the entire body.
            let phase = p.phase - p.span * u + steering.offset(u, side);
            let effort = gait::effort(&p, u, side);
            let downstroke = 0.5 - 0.5 * phase.cos();
            let wash = ease((effort - 0.09) / 0.64) * (0.20 + 0.80 * downstroke);
            let squeeze = lift * (if j < 2 { 0.54 } else { 0.38 });
            near * squeeze + reach * ((0.74 + 0.7 * burst) * wash + 1.43 * burst)
        } else {
            let sweep = 0.0215 * (rim(&last, before, u, side) - rim(&p, look, u, side));
            let speed = HZ * (sweep + (last.center.1 - y).min(0.) / size);
            let press = ease((speed - 0.023) / 0.105);
            // Only a trace of grit is displaced on the final approach.
            let contact = land * ease((look.grounded - 0.63) / 0.28);
            0.052 * near * contact + 0.29 * reach * press
        };
        plume.load[j] = sand * load;
    }
    // Drop imperceptible loads before caching or uploading the kick.
    if plume.load.iter().any(|&power| power > 0.02) {
        plume
    } else {
        Plume::default()
    }
}

#[derive(Default)]
pub struct Sediment {
    slots: [[Option<(i32, Plume)>; SILT_SAMPLES]; SWIMMERS],
}

impl Sediment {
    pub fn sample(&mut self, alarms: &Alarms, now: f32, out: &mut [Plume; SILT_CAPACITY]) -> usize {
        let last = ((now * HZ).floor() as i32).max(i32::MIN + SILT_SAMPLES as i32);
        let mut count = 0;
        for (id, slots) in self.slots.iter_mut().enumerate() {
            for tick in last - (SILT_SAMPLES as i32 - 1)..=last {
                let slot = &mut slots[tick.rem_euclid(SILT_SAMPLES as i32) as usize];
                let mut plume = match *slot {
                    Some((at, p)) if at == tick => p,
                    _ => {
                        let p = emission(alarms, id, tick);
                        *slot = Some((tick, p));
                        p
                    }
                };
                if plume.origin[2] > 0. {
                    plume.origin[3] = now - tick as f32 / HZ;
                    out[count] = plume;
                    count += 1;
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::alarm::origin;

    fn peak(alarms: &Alarms, id: usize, from: i32, until: i32) -> f32 {
        (from * HZ as i32..until * HZ as i32)
            .map(|tick| emission(alarms, id, tick).load.iter().sum())
            .fold(0., f32::max)
    }

    #[test]
    fn land_settle_lift_and_leave_clear_water_over_pavement() {
        let alarms = Alarms::default();
        let landing = peak(&alarms, 0, 16, 18);
        let leaving = peak(&alarms, 0, 19, 21);
        assert!(landing > 0. && landing < 0.3 * leaving);
        assert_eq!(peak(&alarms, 0, 18, 19), 0.);
        assert_eq!(peak(&alarms, 0, 3, 7), 0.);
        assert!(peak(&alarms, 1, 26, 32) > 0.);
        assert_eq!(peak(&alarms, 2, 10, 12), 0.);
    }

    #[test]
    fn ordinary_launch_only_stirs_the_bank_on_its_downstroke() {
        let alarms = Alarms::default();
        for (id, start) in [(0, 19), (1, 30)] {
            let mut first = [None; 2];
            for tick in start * 6..(start + 2) * 6 {
                let t = tick as f32 / HZ;
                let (p, look) = alarms.pose(id, t);
                let (last, before) = alarms.pose(id, (tick - 1) as f32 / HZ);
                let plume = emission(&alarms, id, tick);
                assert_eq!(plume.axis[3], 0.);
                for (j, load) in plume.load.into_iter().enumerate() {
                    if load == 0. {
                        continue;
                    }
                    first[j / 2].get_or_insert(tick);
                    let u = (0.125 - if j < 2 { 0.052 } else { -0.059 }) * 3.3;
                    let side = if j % 2 == 0 { -1. } else { 1. };
                    assert!(rim(&last, before, u, side) > rim(&p, look, u, side));
                }
            }
            assert!(first[0].unwrap() < first[1].unwrap());
        }
    }

    #[test]
    fn a_startled_launch_stirs_more_and_leaves_the_cloud_behind() {
        let mut alarms = Alarms::default();
        let normal = peak(&alarms, 0, 19, 21);
        let V(x, _, z) = alarms.pose(0, 18.).0.center;
        alarms.tap(origin(V(x, 0., z)), 18.);
        assert!(peak(&alarms, 0, 18, 19) > 2. * normal);
        let mut history = Sediment::default();
        let mut data = [Plume::default(); SILT_CAPACITY];
        let n = history.sample(&alarms, 18.6, &mut data);
        let burst = *data[..n].iter().find(|p| p.axis[3] > 0.9).unwrap();
        let n = history.sample(&alarms, 19.9, &mut data);
        let older = data[..n]
            .iter()
            .find(|p| p.axis[2] == burst.axis[2])
            .unwrap();
        let V(a, _, b) = alarms.pose(0, 19.9).0.center;
        assert_eq!(older.origin[..3], burst.origin[..3]);
        assert!((older.origin[3] - burst.origin[3] - 1.3).abs() < 1e-5);
        assert!((older.origin[0] - a).hypot(older.origin[1] - b) > 0.10);
        let n = history.sample(&alarms, 22., &mut data);
        assert!(data[..n].iter().all(|p| p.axis[2] != burst.axis[2]));
    }

    #[test]
    fn cached_kicks_match_snapshots_across_a_pause_a_splash_and_a_seek() {
        let mut alarms = Alarms::default();
        let mut history = Sediment::default();
        let mut live = [Plume::default(); SILT_CAPACITY];
        let mut fresh = live;
        for t in [15., 16., 17.6, 18., 18., 18.4, 19.3, 22., 27., 19.7] {
            if t == 18. {
                let V(x, _, z) = alarms.pose(0, t).0.center;
                alarms.tap(origin(V(x, 0., z)), t);
            }
            let n = history.sample(&alarms, t, &mut live);
            let m = Sediment::default().sample(&alarms, t, &mut fresh);
            assert_eq!(live[..n], fresh[..m]);
        }
    }
}
