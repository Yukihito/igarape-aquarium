//! Approximate threat from an approaching swimmer in the same hollow.
//! Thresholds and reaction times are staging choices.
use super::{Alarms, CRAWLERS, SWIMMERS, Swimmer, V, gait, height};
use crate::abi::{CONTACT_HZ, TRACK_SECONDS};

#[derive(Default)]
pub(super) struct History {
    tracks: super::olenoides::Tracks,
    next: i32,
    inside: [bool; CRAWLERS.len()],
}

// The moving silhouette and displaced water are approximated by the
// nearest part of the trunk. No perception through the bank of a pool.
fn passage(p: &Swimmer, q: V) -> (f32, bool) {
    let V(x, _, z) = p.center;
    let size = p.size;
    let forward = p.forward;
    if (q.0 - x).hypot(q.2 - z) > 0.48 * size {
        return (0., false);
    }
    let target = V(q.0, height(q.0, q.2) + 0.013, q.2);
    let d = target - p.center;
    let along = d.dot(forward);
    let offset = d - forward * along.clamp(-0.17 * size, 0.17 * size);
    let range = offset.len() / size;
    if range > 0.30 || offset.1 > 0.012 {
        return (0., false);
    }
    let closing = gait::ease((along / size + 0.015) / 0.23);
    let speed = gait::ease(p.speed / 0.16);
    let pressure = closing * speed;
    let reach = 0.137 + 0.120 * pressure;
    let near = range < 0.201 && along > -0.015 * size && speed > 0.18;
    if range > reach && !near {
        return (0., false);
    }
    if (1..5).any(|i| {
        let r = target - offset * (i as f32 / 5.);
        height(r.0, r.2) >= r.1
    }) {
        return (0., false);
    }
    let strength = if range <= reach && speed > 0.04 && along > -0.04 * size {
        0.52 + 0.32 * pressure + 0.16 * gait::ease((0.16 - range) / 0.09)
    } else {
        0.
    };
    (strength, near)
}

impl Alarms {
    pub fn imprints(&mut self) -> &[crate::abi::Imprint] {
        self.passages.tracks.samples()
    }

    // Only the live pool has both animals. Step their perception on a
    // common clock; drawing, contact tests and past wake samples never
    // emit new stimuli. Catch up missed ticks even on a direct snapshot.
    pub fn advance_encounters(&mut self, t: f32, bed: &super::Touch) {
        let last = (t * CONTACT_HZ as f32).floor() as i32;
        // A late --time snapshot needs only the recent patrols. Don't
        // simulate a whole day of footsteps to reconstruct a few seconds.
        if self.passages.next > last + 1 {
            let mut walkers = std::mem::take(&mut self.crawlers);
            for walker in &mut walkers {
                walker.alarm = Default::default();
            }
            *self = Self::default();
            self.crawlers = walkers;
        }
        let first = (last - CONTACT_HZ as i32 * 180).max(0);
        self.passages.next = self.passages.next.max(first);
        while self.passages.next <= last {
            let tick = self.passages.next;
            self.passages.next += 1;
            let dt = 1. / CONTACT_HZ as f32;
            let at = tick as f32 * dt;
            if last - tick < (CONTACT_HZ * TRACK_SECONDS) as i32 {
                self.passages
                    .tracks
                    .advance(at, dt, &self.crawlers, &bed.crawl);
            }
            for id in 0..SWIMMERS {
                let (p, _) = self.pose(id, at);
                for (i, &(pool, _, _)) in CRAWLERS.iter().enumerate() {
                    if pool != id {
                        continue;
                    }
                    let crawler = &mut self.crawlers[i];
                    let (threat, near) = passage(&p, crawler.point(i, at));
                    // React to arrival, not a body already present when the
                    // scene opens, or every stroke during the same pass.
                    let entered = tick != first && !self.passages.inside[i];
                    self.passages.inside[i] = threat > 0. || (near && self.passages.inside[i]);
                    crawler
                        .alarm
                        .passing(at, if entered { threat } else { 0. }, near);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::alarm::origin;
    use crate::life::{Spine, attention, crawler_path};

    fn bed() -> &'static crate::life::Touch {
        static TOUCH: std::sync::OnceLock<crate::life::Touch> = std::sync::OnceLock::new();
        TOUCH.get_or_init(|| {
            crate::life::Touch::new(crate::street::drift(&mut crate::Mesh::default()))
        })
    }

    #[test]
    fn the_moving_crawler_draws_a_look_then_freezes_until_the_swimmer_passes() {
        let mut a = Alarms::on_bed(bed());
        a.advance_encounters(36.75, bed());
        let before = a.crawlers[2].point(2, 36.75);
        let (_, look) = a.pose(0, 36.75);
        assert!(look.interest > 0.9 && look.yaw > 0.2 && look.verify == 0.);
        a.advance_encounters(37.5, bed());
        let (p, look) = a.pose(0, 37.5);
        let held = a.crawlers[2].point(2, 37.5);
        assert_ne!(before, held);
        assert!(look.verify > 0.7 && look.grasp == 0.);
        let hooks = |l| Spine::new(0, 37.5, &p, l).hooks();
        let normal = hooks(attention::Look { verify: 0., ..look });
        let [left, right] = hooks(look);
        assert!((right - normal[1]).len() > (left - normal[0]).len() + 0.002);
        a.advance_encounters(38.2, bed());
        assert_eq!(a.pose(0, 38.2).1.interest, 0.);
        assert!(attention::sample(0, 38.2).1.interest > 0.);
        a.advance_encounters(42., bed());
        assert_eq!(a.crawlers[2].point(2, 42.), held);
        assert!((held - crawler_path(2, 42.).0).len() > 0.04);
        a.advance_encounters(47., bed());
        assert!((held - a.crawlers[2].point(2, 47.)).len() > 0.01);
    }

    #[test]
    fn a_crawler_already_frozen_by_a_ripple_is_not_a_moving_target() {
        let mut a = Alarms::on_bed(bed());
        a.advance_encounters(34.9, bed());
        let q = a.crawlers[2].point(2, 34.9);
        a.crawlers[2].listen(2, origin(q), 34.9, 1., 0.68, |t| t * 0.44);
        a.advance_encounters(36.75, bed());
        assert!(a.crawlers[2].alarm.still_since(36.75).is_some());
        let (_, look) = a.pose(0, 36.75);
        assert_eq!((look.interest, look.verify), (0., 0.));
    }

    #[test]
    fn snapshot_and_slow_frames_agree_and_do_not_interrupt_the_opening_crossing() {
        let mut live = Alarms::on_bed(bed());
        for frame in 0..=156 {
            let t = frame as f32 * 0.24;
            live.advance_encounters(t, bed());
            if t < 16. {
                assert_eq!(live.crawlers[0].point(0, t), crawler_path(0, t).0);
            }
        }
        for t in [37.5, 37.5, 42., 47., 37.5] {
            live.advance_encounters(t, bed());
            let mut seek = Alarms::on_bed(bed());
            seek.advance_encounters(t, bed());
            for i in 0..CRAWLERS.len() {
                assert_eq!(live.crawlers[i].point(i, t), seek.crawlers[i].point(i, t));
            }
            assert!(
                live.imprints() == seek.imprints(),
                "different prints at {t}"
            );
            let (p, look) = live.pose(0, t);
            let (q, other) = seek.pose(0, t);
            assert_eq!(p.center, q.center);
            assert_eq!((look.yaw, look.verify), (other.yaw, other.verify));
        }
    }

    #[test]
    fn only_loaded_claws_score_sand_and_old_tracks_expire() {
        let mut a = Alarms::on_bed(bed());
        a.advance_encounters(0., bed());
        assert!(a.imprints().is_empty());
        a.advance_encounters(18., bed());
        let prints = a.imprints();
        // On the hard pavement under the shallow sheet of water
        // the same leg cycles must not leave a second trackway.
        assert!(!prints.iter().any(|p| p.site[2] == 0.));
        let seventh = |p: &&crate::abi::Imprint| p.site[2] == 6.;
        assert!(prints.iter().filter(seventh).count() > 150);
        // The antennae are still sweeping, but the feet have stopped.
        assert!(prints.iter().filter(seventh).all(|p| p.site[3] < 17.));
        a.advance_encounters(42., bed());
        let prints = a.imprints();
        assert!(
            prints
                .iter()
                .all(|p| p.site[3] > 42. - TRACK_SECONDS as f32)
        );
        assert!(prints.iter().filter(seventh).any(|p| p.site[3] > 20.));
        assert!(!prints.iter().any(|p| p.site[2] == 2. && p.site[3] > 37.5));
    }

    #[test]
    fn all_pools_react_locally_and_crawlers_do_not_jump_or_reverse() {
        let mut alarms = Alarms::on_bed(bed());
        let mut seen = [false; SWIMMERS];
        let mut checked = [false; SWIMMERS];
        let mut last = [V::default(); CRAWLERS.len()];
        let mut clock = [0.; CRAWLERS.len()];
        let mut peak = 0f32;
        for frame in 0..=1600 {
            let t = frame as f32 * 0.125;
            alarms.advance_encounters(t, bed());
            for (i, &(pool, _, _)) in CRAWLERS.iter().enumerate() {
                let crawler = &alarms.crawlers[i];
                let q = crawler.point(i, t);
                if frame > 0 {
                    peak = peak.max((last[i] - q).len());
                }
                let phase = crawler.alarm.clock(t);
                assert!(phase >= clock[i], "backward step {i} at {t}");
                clock[i] = phase;
                last[i] = q;
                seen[pool] |= crawler.alarm.still_since(t).is_some();
            }
            for (id, check) in checked.iter_mut().enumerate() {
                let (p, look) = alarms.pose(id, t);
                *check |= look.verify > 0.1;
                let margins = crate::life::margins(&p, &Spine::trunk(id, &p, look));
                assert!(
                    margins.0 > 0. && margins.1 > 0.,
                    "clearance {id} at {t}: {margins:?}"
                );
            }
        }
        assert!(checked.into_iter().all(|v| v));
        assert!(seen.into_iter().all(|v| v));
        assert!(peak < 0.0045);
    }
}
