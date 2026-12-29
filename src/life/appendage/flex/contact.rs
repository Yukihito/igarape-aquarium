//! A hypothetical tactile response. Sample the unopposed sweep, not the
//! retracted pose, so moving clear does not immediately restart the reach.
use super::{Carry, Look, Swimmer, V, chain, ease, section};
use crate::{
    life::{
        Alarms, SWIMMERS, Spine,
        appendage::{dorsal, terminal},
        gait,
        spine::Head,
    },
    street::{Stones, height},
};

fn intent(id: usize, time: f32, p: &Swimmer, look: Look) -> [f32; 2] {
    let calm = (1. - look.alert)
        * (1. - look.flinch)
        * (1. - look.interest)
        * (1. - look.grasp)
        * (1. - look.reach);
    if calm <= 0. {
        return [0.; 2];
    }
    let pause = gait::pause(id, time);
    let age = time - pause.middle + pause.half;
    let seed = 0.73 * pause.middle + id as f32 * 1.7;
    let lead = seed.sin().signum();
    let slow = ease((0.22 - p.speed) / 0.11) * ease((p.center.1 + 0.085) / 0.032);
    let phase = (1.43 + 0.086 * id as f32) * time + 0.49 * (0.8 * time).sin() + id as f32;
    [-1., 1.].map(|side| {
        // A brief check after settling, before the first launch stroke.
        // The first side and delay change between rests.
        let delay = if side == lead {
            0.
        } else {
            0.66 + 0.11 * seed.cos()
        };
        let a = age - 1.14 - delay;
        let settle = look.grounded * ease(a / 0.64) * ease((1.24 - a) / 0.46);
        // Occasionally trail one comb low through a slow shoal turn.
        let skim = slow * ease((side * phase.sin() - 0.20) / 0.75);
        calm * settle.max(skim)
    })
}

struct Sweep<'a> {
    stones: &'a Stones,
    head: Head,
    carry: Carry,
    id: usize,
    time: f32,
}

impl<'a> Sweep<'a> {
    fn new(stones: &'a Stones, id: usize, time: f32, p: &Swimmer, look: Look) -> Self {
        Self {
            stones,
            head: Head::new(p, &Spine::trunk(id, p, look)),
            carry: Carry::new(id, time, p, look),
            id,
            time,
        }
    }

    // Test the two unequal terminal points and the projecting dorsal
    // spines, each rigidly attached to its own podomere, as in the mesh.
    fn gap(&mut self, arm: usize, amount: f32) -> (f32, f32) {
        let side = [-1., 1.][arm];
        self.carry.look.probe[arm] = amount;
        let joints = chain(self.id, self.time, side, &self.carry);
        let mut gap = (f32::INFINITY, 0.);
        let mut test = |j: usize, tip: V| {
            let (q, d) = joints[j - 2];
            let p = self.head.at(q.apply(tip) + d);
            let bed = height(p.0, p.2);
            let top = self.stones.top(p).unwrap_or(bed).max(bed);
            if p.1 - top < gap.0 {
                gap = (p.1 - top, top - bed);
            }
        };
        for spine in terminal(section(side, 14, 0.63)) {
            test(14, spine.at(1.));
        }
        for j in 11..=13 {
            test(j, dorsal(section(side, j, 0.817), j).at(1.));
        }
        gap
    }

    // Limit joint motion instead of pushing individual vertices upward.
    fn limit(&mut self, arm: usize, amount: f32) -> f32 {
        if amount == 0. || self.gap(arm, amount).0 >= 0.0003 {
            return amount;
        }
        let (mut lo, mut hi) = (0., amount);
        for _ in 0..9 {
            let mid = 0.5 * (lo + hi);
            if self.gap(arm, mid).0 < 0.0003 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        lo
    }
}

const HZ: f32 = 40.;
const SAMPLES: usize = 26;
type PressureHistory = [Option<(i32, [f32; 2])>; SAMPLES];

#[derive(Default)]
pub struct Touch {
    pub(super) stones: Stones,
    pub(in crate::life) crawl: [crate::life::olenoides::Bed; crate::life::CRAWLERS.len()],
    history: [PressureHistory; SWIMMERS],
}

impl Touch {
    pub fn new(stones: Stones) -> Self {
        Self {
            crawl: std::array::from_fn(|i| crate::life::olenoides::Bed::new(i, &stones)),
            stones,
            ..Self::default()
        }
    }

    // Only a short history is needed. Reconstruct the same pressures on a
    // direct seek, at low frame rates, or after changing the tracked animal.
    fn pressure(&self, alarms: &Alarms, id: usize, t: f32) -> [f32; 2] {
        let (p, look) = alarms.pose(id, t);
        let time = alarms.clock(id, t);
        let reach = intent(id, time, &p, look);
        if reach == [0.; 2] {
            return [0.; 2];
        }
        let mut sweep = Sweep::new(&self.stones, id, time, &p, look);
        std::array::from_fn(|arm| {
            if reach[arm] == 0. {
                return 0.;
            }
            let (gap, step) = sweep.gap(arm, reach[arm]);
            // Sand gives a little. A proud stone interrupts the stroke.
            ease((0.0005 - gap) / 0.00065) * (0.17 + 0.62 * ease(step / 0.003))
        })
    }

    pub(in crate::life) fn response(
        &mut self,
        alarms: &Alarms,
        id: usize,
        t: f32,
        p: &Swimmer,
        look: Look,
    ) -> [f32; 2] {
        let time = alarms.clock(id, t);
        let reach = intent(id, time, p, look);
        if reach == [0.; 2] {
            return reach;
        }
        let mut pull = [0f32; 2];
        let last = (t * HZ).floor() as i32;
        for tick in last - (SAMPLES as i32 - 1)..=last {
            let i = tick.rem_euclid(SAMPLES as i32) as usize;
            let at = tick as f32 / HZ;
            let loads = match self.history[id][i] {
                Some((n, loads)) if n == tick => loads,
                _ => {
                    let loads = self.pressure(alarms, id, at);
                    self.history[id][i] = Some((tick, loads));
                    loads
                }
            };
            // Stop at contact, recoil briskly, hesitate, then relax.
            let age = t - at;
            let weight = ease((age - 0.055) / 0.13) * ease((0.62 - age) / 0.34);
            for (v, load) in pull.iter_mut().zip(loads) {
                *v = v.max(weight * load);
            }
        }
        let mut sweep = Sweep::new(&self.stones, id, time, p, look);
        std::array::from_fn(|arm| sweep.limit(arm, reach[arm]) * (1. - pull[arm]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::Poses;

    #[test]
    fn only_the_side_that_hits_stone_checks_and_withdraws() {
        let alarms = Alarms::default();
        let mut touch = Touch::new(crate::street::drift(&mut crate::Mesh::default()));
        let mut bare = Touch::default();
        let sample = |bed: &mut Touch, t| {
            let (p, look) = alarms.pose(0, t);
            bed.response(&alarms, 0, t, &p, look)
        };
        let on = sample(&mut touch, 17.45);
        let held = sample(&mut touch, 17.5);
        let withdrawn = sample(&mut touch, 17.68);
        assert!((on[1] - held[1]).abs() < 0.03 && held[1] > 0.4);
        assert!(withdrawn[1] < 0.16 && sample(&mut bare, 17.68)[1] > 0.65);
        assert_eq!(withdrawn[0], 0.);
        // The other arm still brushes sand on its own schedule.
        assert_eq!(sample(&mut touch, 18.35)[0], sample(&mut bare, 18.35)[0]);
        assert!(sample(&mut touch, 18.35)[0] > 0.7);

        let hooks = |bed: &mut Touch, t| {
            let mut poses = Poses::default();
            alarms.sample_on_bed(&mut poses, t, Some(bed));
            poses.joints[0].hooks()
        };
        let after_seek = hooks(&mut touch, 17.62);
        let empty = hooks(&mut bare, 17.62);
        assert_eq!(after_seek[0], empty[0]);
        assert!((after_seek[1] - empty[1]).len() > 0.007);
        for frame in 0..38 {
            hooks(&mut touch, 17. + frame as f32 / 60.);
        }
        assert_eq!(hooks(&mut touch, 17.62), after_seek);
        // Stalking and gripping prey keep the original interception pose.
        for t in [25.8, 26.2, 26.6, 27.1] {
            let mut expected = Poses::default();
            alarms.sample(&mut expected, t);
            assert_eq!(hooks(&mut touch, t), expected.joints[0].hooks());
        }
    }
}
