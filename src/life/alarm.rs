//! A short defensive response to a pressure front. The latency, thresholds
//! and motion are animation choices, not measured radiodont behaviour.
use super::{SWIMMERS, Swimmer, V, attention::Look, gait::ease, wake};
use crate::street::shoreline::Source;

pub fn step_radius(age: f32) -> f32 {
    0.075 + 0.74 * age
}

#[derive(Clone, Copy, Default)]
struct Flinch {
    start: f32,
    strength: f32,
}

#[derive(Clone, Copy, Default)]
struct Flight {
    // A second disturbance must not undo a previously interrupted hunt.
    previous: Option<f32>,
    start: f32,
    prior: f32,
    gain: f32,
    skip: f32,
    turn: f32,
}

const RETURN: f32 = 2.8;

impl Flight {
    // Scout a complete departure once, including both ends and the
    // outside lobes. Shorten the turn near the broken asphalt lip.
    fn fit(mut self, id: usize, crawlers: &Crawlers) -> Self {
        for _ in 0..3 {
            if (1..=55).all(|i| {
                let (p, look) = self.pose(id, self.start + i as f32 * 0.05, crawlers);
                let spine = super::Spine::trunk(id, &p, look);
                // The belly may still be lifting off before the turn.
                super::margins(&p, &spine).0 > 0.005 * (1. - look.grounded)
            }) {
                return self;
            }
            self.turn *= 0.48;
        }
        self.turn = 0.;
        self
    }

    fn progress(self, t: f32) -> (f32, f32) {
        let u = ((t - self.start - 0.24) / 1.35).clamp(0., 1.);
        let x = ease(u);
        // Spend most of the skipped time in the almost motionless part
        // of the hover. Reach the first normal beat at swimming speed.
        let shift = self.prior + self.gain * x + self.skip * x * (2. - x);
        let pace = 1. + (self.gain + 2. * self.skip * (1. - x)) * 6. * u * (1. - u) / 1.35;
        (shift, pace)
    }

    // Blending unwrapped phase keeps the lobes moving evenly through a
    // shortened hover. Share the correction with wake reconstruction.
    fn phase_delta(self, id: usize, t: f32) -> f32 {
        let age = t - self.start;
        if self.skip == 0. || !(0.0..RETURN).contains(&age) {
            return 0.;
        }
        let phase = |shift| super::gait::phase(id, t + shift);
        let a = phase(self.prior);
        let b = phase(self.prior + self.gain + self.skip);
        a + (b - a) * ease(age / RETURN) - phase(self.progress(t).0)
    }

    fn pose(self, id: usize, t: f32, crawlers: &Crawlers) -> (Swimmer, Look) {
        let age = t - self.start;
        let (shift, pace) = self.progress(t);
        let flight = (self.gain > 0.).then_some(self.start + self.prior);
        let observe =
            |calm| super::hunt::observe(id, t, shift, calm, [flight, self.previous], crawlers);
        if self.gain == 0. || !(0.0..RETURN).contains(&age) {
            return observe(1.);
        }
        // Drop the old target before changing clocks. Don't turn back
        // towards it while accelerating past it.
        let alert = ease(age / 0.24) * ease((RETURN - age) / 0.92);
        let (mut p, mut look) = observe(1. - alert);
        look.alert = alert;
        p.phase += self.phase_delta(id, t);
        p.speed *= pace;
        // Start the differential stroke before the trunk bends. Steer
        // back gently while the last loaded stroke travels down the body.
        let bend = ease((age - 0.065) / 0.40) * ease((1.22 - age) / 0.76);
        let recover = ease((age - 0.84) / 0.77) * ease((RETURN - age) / 1.19);
        let steering = self.turn * (bend - 0.42 * recover);
        p.trim += (0.445 * steering - p.trim) * alert;
        for (j, power) in p.power.iter_mut().enumerate() {
            let a = age - 0.17 * j as f32;
            let beat = ease((a - 0.07) / 0.18) * ease((1.65 - a) / 0.7);
            *power += (1.08 - *power) * beat;
        }
        look.veer = 0.62 * steering;
        let V(a, _, b) = p.forward;
        let side = V(a, 0., b).cross(V::UP).unit();
        let out = ease((age - 0.2) / 0.97) * ease((RETURN - age) / 1.63);
        let lateral = 0.096 - 0.036 * ease(self.skip);
        let offset = side * (lateral * self.turn * out * p.size);
        p.center.0 += offset.0;
        p.center.2 += offset.2;
        (p, look)
    }
}

pub(super) type Crawlers = [super::olenoides::Walker; crate::abi::CRAWLERS];

#[derive(Default)]
pub struct Alarms {
    flinches: [Flinch; SWIMMERS],
    flights: [Flight; SWIMMERS],
    pub(super) crawlers: Crawlers,
    pub(super) passages: super::passage::History,
}

impl Alarms {
    pub fn escaping(&self, time: f32) -> u32 {
        self.flights
            .iter()
            .enumerate()
            .fold(0, |mask, (i, flight)| {
                if flight.gain > 0. && (0.0..RETURN).contains(&(time - flight.start)) {
                    mask | (1 << i)
                } else {
                    mask
                }
            })
    }

    pub fn on_bed(touch: &super::Touch) -> Self {
        Self {
            crawlers: std::array::from_fn(|i| super::olenoides::Walker::new(i, &touch.crawl[i])),
            ..Default::default()
        }
    }

    pub fn tap(&mut self, origin: Source<'_>, time: f32) {
        // Match ring() in assets/shaders/contact_waves.h.
        self.disturb(origin, time, 1., 0.68, |age| 0.44 * age);
    }

    pub fn step(&mut self, origin: Source<'_>, time: f32, strength: f32) {
        self.disturb(origin, time, strength, 1.12, step_radius);
    }

    fn disturb(
        &mut self,
        origin: Source<'_>,
        time: f32,
        strength: f32,
        range: f32,
        radius: fn(f32) -> f32,
    ) {
        let source = origin.point();
        for (i, animal) in self.crawlers.iter_mut().enumerate() {
            animal.listen(i, origin, time, strength, range, radius);
        }
        for id in 0..SWIMMERS {
            let old = self.flights[id];
            // Keep the previous departure until even the last emitted
            // ring has faded. Multiple footfalls cannot restart a turn.
            if old.gain > 0. && time >= old.start && time - old.start < RETURN + wake::LIFETIME {
                continue;
            }
            let prior = old.progress(time).0;
            // Intersect the expanding wave with the moving trunk once,
            // at emission, independent of render cadence or pauses.
            for j in 0..=32 {
                let delay = j as f32 * 0.05;
                let r = radius(delay);
                if r > range {
                    break;
                }
                let t = time + delay;
                let (p, _) = old.pose(id, t, &self.crawlers);
                let V(x, y, z) = p.center;
                let size = p.size;
                let V(a, _, b) = p.forward;
                let forward = V(a, 0., b).unit();
                let d = V(x, 0., z) - source;
                if j == 0 && d.len() > range + 1.0 {
                    break;
                }
                let nearest = d - forward * d.dot(forward).clamp(-0.14 * size, 0.13 * size);
                if nearest.len() > r + 0.045 * size {
                    continue;
                }
                let power =
                    strength * (1. - ease(r / range)) * (1. - 0.23 * ease((-y - 0.05) / 0.17));
                if power < 0.16 || !origin.reaches(source + nearest) {
                    break;
                }
                let start = t + 0.095 + 0.017 * id as f32;
                let flinch = &mut self.flinches[id];
                if flinch.strength == 0.
                    || time - flinch.start > 1.2 + wake::LIFETIME
                    || (time < flinch.start && start < flinch.start)
                {
                    *flinch = Flinch {
                        start,
                        strength: (0.36 + power).min(1.),
                    };
                }
                if power > 0.50 && (old.gain == 0. || time >= old.start || start < old.start) {
                    let lateral = d.dot(forward.cross(V::UP));
                    let sign = if lateral.abs() > 0.016 {
                        lateral.signum()
                    } else {
                        p.steering.now.signum()
                    };
                    // End a long hover early. Keep the progress gained
                    // on the circuit instead of sliding back into place.
                    let mut skip = 0.;
                    while skip < 4.8 && super::swimmer(id, start + prior + skip).settle > 0.70 {
                        skip += 0.20;
                    }
                    let gain = 0.52 + 0.62 * power;
                    let turn = sign * (0.52 + 0.48 * power);
                    self.flights[id] = Flight {
                        previous: if time >= old.start && old.gain > 0. {
                            Some(old.start + old.prior)
                        } else {
                            old.previous
                        },
                        start,
                        prior,
                        gain,
                        skip,
                        turn,
                    }
                    .fit(id, &self.crawlers);
                }
                break;
            }
        }
    }

    pub(super) fn clock(&self, id: usize, t: f32) -> f32 {
        t + self.flights[id].progress(t).0
    }

    pub(super) fn wave_phase(&self, id: usize, t: f32, u: f32, side: f32) -> f32 {
        super::gait::wave_phase(id, self.clock(id, t), u, side)
            + self.flights[id].phase_delta(id, t)
    }

    pub(super) fn pose(&self, id: usize, t: f32) -> (Swimmer, Look) {
        let flight = self.flights[id];
        let (mut p, mut look) = flight.pose(id, t, &self.crawlers);
        // The escape strokes are additional work, outside the routine
        // gait. Coast briefly once the body has cleared the disturbance.
        if flight.gain > 0. {
            let age = t - flight.start;
            let recovery = ease((age - 1.55) / 0.85) * ease((4. - age) / 1.60);
            for power in &mut p.power {
                *power *= 1. - 0.36 * recovery;
            }
        }
        let reflex = |age: f32| ease(age / 0.16) * ease((0.82 - age) / 0.50);
        let f = self.flinches[id];
        look.flinch = f.strength * reflex(t - f.start);
        if flight.gain > 0. {
            look.flinch = look.flinch.max(reflex(t - flight.start));
        }
        look.dip -= 0.055 * look.flinch;
        for power in &mut p.power {
            *power *= 1. - 0.40 * look.flinch;
        }
        (p, look)
    }
}

#[cfg(test)]
pub(super) fn origin(p: V) -> Source<'static> {
    static WATER: std::sync::LazyLock<crate::street::shoreline::Waterline> =
        std::sync::LazyLock::new(Default::default);
    WATER.contact(p).expect("test ripple must start in water")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{Spine, margins, swimmer};
    fn flank(t: f32, distance: f32) -> V {
        let p = swimmer(0, t);
        let V(x, _, z) = p.center;
        let V(a, _, b) = p.forward;
        V(x, 0., z) + V(-b, 0., a).unit() * distance
    }

    #[test]
    fn a_wave_has_to_arrive_and_a_soft_step_only_interrupts_the_stroke() {
        let t = 18.;
        let mut alarms = Alarms::default();
        alarms.step(origin(flank(t, 0.25)), t, 0.42);
        assert_eq!(alarms.pose(0, t + 0.15).1.flinch, 0.);
        let (p, look) = alarms.pose(0, t + 0.56);
        assert!(look.flinch > 0.5);
        assert_eq!(p.center, Alarms::default().pose(0, t + 0.56).0.center);
        assert_eq!(look.grounded, 1.);
        assert_eq!(alarms.pose(0, t + 1.7).1.flinch, 0.);
        assert_eq!(alarms.clock(0, t + 2.), t + 2.);
        assert!(alarms.flinches[1..].iter().all(|f| f.strength == 0.));
        let mut slow = Alarms::default();
        slow.tap(origin(flank(t, 0.25)), t);
        assert!(slow.flinches[0].start > alarms.flinches[0].start + 0.16);
    }

    #[test]
    fn a_close_splash_breaks_a_hover_and_does_not_restart_on_each_step() {
        let t = 17.65;
        for side in [-1., 1.] {
            let mut alarms = Alarms::default();
            let at = flank(t, 0.13 * side);
            alarms.tap(origin(at), t);
            let start = alarms.flights[0].start;
            assert!(start > t && start < t + 0.4);
            let (p, look) = alarms.pose(0, start + 0.50);
            assert!(look.veer * side < -0.2);
            let V(x, _, z) = p.center;
            let V(a, _, b) = swimmer(0, start + 0.50).center;
            assert!((V(x, 0., z) - at).len() > (V(a, 0., b) - at).len());
            alarms.step(origin(at), start + 0.5, 1.);
            assert_eq!(alarms.flights[0].start, start);
            let (gone, look) = alarms.pose(0, start + RETURN);
            assert!(look.veer.abs() < 1e-6);
            assert!(gone.center.0 - a > 0.10);
            assert_eq!(alarms.clock(1, start + RETURN), start + RETURN);
        }
    }

    #[test]
    fn cutting_short_a_hover_does_not_fast_forward_the_flaps() {
        let t = 17.65;
        let mut alarms = Alarms::default();
        alarms.tap(origin(flank(t, 0.13)), t);
        let mut prior = alarms.pose(0, t).0.phase;
        for i in 1..=210 {
            let now = t + i as f32 / 60.;
            let next = alarms.pose(0, now).0.phase;
            let rate = (next - prior) * 60. / super::super::TAU;
            assert!((0.1..3.5).contains(&rate), "{rate} Hz at {now}");
            prior = next;
        }
    }

    #[test]
    fn an_escape_preserves_existing_wakes_and_replays_new_ones() {
        let mut alarms = Alarms::default();
        let mut poses = super::super::Poses::default();
        let t = 6.5;
        alarms.sample(&mut poses, t);
        let prior = alarms.wakes(&poses, t);
        alarms.tap(origin(flank(t, 0.12)), t);
        assert_eq!(prior, alarms.wakes(&poses, t));
        let at = |t| {
            let mut poses = super::super::Poses::default();
            alarms.sample(&mut poses, t);
            alarms.wakes(&poses, t)[0]
        };
        let a = at(t + 1.);
        let b = at(t + 1.1);
        assert_eq!(a, at(t + 1.));
        assert!(a.arcs.iter().any(|arc| {
            arc[3] > 0.
                && b.arcs
                    .iter()
                    .any(|next| next[..2] == arc[..2] && (next[2] - arc[2] - 0.035).abs() < 1e-5)
        }));
    }

    #[test]
    fn escape_keeps_the_whole_body_between_sand_and_surface() {
        let mut worst = (1., 0, 0., 0., 0.);
        let mut top = 1f32;
        for id in 0..SWIMMERS {
            for k in 0..180 {
                let t = k as f32 * 0.55;
                let V(x, _, z) = swimmer(id, t).center;
                let V(a, _, b) = swimmer(id, t).forward;
                for side in [-1., 1.] {
                    let mut alarms = Alarms::default();
                    alarms.step(origin(V(x, 0., z) + V(-b, 0., a) * (0.09 * side)), t, 1.);
                    for j in 0..=56 {
                        let age = j as f32 * 0.05;
                        let (p, look) = alarms.pose(id, t + age);
                        let (below, above) = margins(&p, &Spine::trunk(id, &p, look));
                        if below < worst.0 {
                            worst = (below, id, t, side, age);
                        }
                        top = top.min(above);
                    }
                }
            }
        }
        assert!(worst.0 > 0. && top > 0., "floor {worst:?}, water {top:?}");
    }
}
