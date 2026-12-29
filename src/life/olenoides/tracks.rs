//! Paired walking traces in loose sand. Record a load once as the
//! stance passes its midpoint, even when several render frames were lost.
use super::{
    V, ease,
    forage::Walker,
    limbs::limb,
    walk::{self, Bed},
};
use crate::{
    abi::{Imprint, TIPS, TRACK_SECONDS},
    life::{CRAWLERS, HOLLOWS, crawler_center},
    math::Rng,
};
use std::collections::VecDeque;

#[derive(Default)]
pub(in crate::life) struct Tracks(VecDeque<Imprint>);

impl Tracks {
    pub(in crate::life) fn advance(
        &mut self,
        now: f32,
        dt: f32,
        walkers: &[Walker; CRAWLERS.len()],
        beds: &[Bed; CRAWLERS.len()],
    ) {
        while self
            .0
            .front()
            .is_some_and(|p| now - p.site[3] >= TRACK_SECONDS as f32)
        {
            self.0.pop_front();
        }
        if now < dt {
            return;
        }
        for (i, w) in walkers.iter().enumerate() {
            let phase = |t| w.sample(i, w.alarm.clock(t)).1;
            let (before, after) = (phase(now - dt), phase(now));
            if after <= before {
                continue;
            }
            let pool = HOLLOWS[CRAWLERS[i].0];
            let size = walk::scale(i);
            for slot in 0..TIPS {
                let Some(angle) = walk::loaded_step(before, after, slot) else {
                    continue;
                };
                if w.alarm.tuck(now, slot) > 0. {
                    continue;
                }
                let leg = limb(slot);
                let anchor = w.anchor(i, angle);
                let p = walk::plant(anchor, leg.foot, size);
                let sand = ease((pool.inset(p.0, p.2) - 0.055) / 0.095);
                if sand == 0. || !beds[i].loose(p) {
                    continue;
                }

                // A short backward rake, not a rut dragged along the route.
                // The lighter end pairs barely score the grains. The middle
                // claws often overlap when they push on the inside of a bend.
                let mut rng = Rng::new((angle.to_bits() as u64) << 16 | (i * TIPS + slot) as u64);
                let f = anchor.forward;
                let across = leg.side * rng.range(0.48, 1.35) + leg.foot.0 * 0.014;
                let dir = (f * -1. + f.cross(V::UP) * across).unit();
                let length = size * leg.size.sqrt() * rng.range(0.95, 1.57);
                let weight = sand * leg.size.powi(3) * rng.range(0.36, 1.12);
                let q = p - crawler_center(i);
                self.0.push_back(Imprint {
                    site: [q.0, q.2, i as f32, now],
                    cut: [dir.0, dir.2, length, weight],
                });
            }
        }
    }

    pub(in crate::life) fn samples(&mut self) -> &[Imprint] {
        self.0.make_contiguous()
    }
}
