//! A short look ahead over the same pebbles the legs stand on. Geometry
//! is indexed by distance, so a delay changes neither decisions nor footfalls.
use super::{V, behavior::Startle, ease, walk::Bed};
use crate::{
    life::{TRACK_X, TRACK_Z, crawler_at, crawler_center, crawler_path},
    math::Rng,
};
use std::{cell::RefCell, collections::VecDeque};

// One span covers about three strides. Continue the phase of the opening
// ellipse so the claws already on the ground keep their original anchors.
const LENGTH: f32 = 0.024;
const RADIUS: f32 = 0.073;
const PHASE: f32 = LENGTH / RADIUS;
const HISTORY: usize = 256;

#[derive(Default)]
pub(in crate::life) struct Walker {
    pub(in crate::life) alarm: Startle,
    trail: Option<RefCell<Trail>>,
}

#[derive(Clone, Copy)]
pub(super) struct Contact {
    pub point: V,
    pub forward: V,
}

fn opening(i: usize, phase: f32) -> Contact {
    let (s, c) = phase.sin_cos();
    Contact {
        point: crawler_at(i, phase),
        forward: V(-TRACK_X * s, 0., TRACK_Z * c).unit(),
    }
}

impl Walker {
    pub(in crate::life) fn new(i: usize, bed: &Bed) -> Self {
        Self {
            alarm: Startle::default(),
            trail: Some(RefCell::new(Trail::new(i, bed))),
        }
    }

    pub(in crate::life) fn point(&self, i: usize, t: f32) -> V {
        self.sample(i, self.alarm.clock(t)).0.point
    }

    pub(super) fn sample(&self, i: usize, t: f32) -> (Contact, f32, [f32; 2]) {
        if let Some(trail) = &self.trail {
            let mut trail = trail.borrow_mut();
            if t >= trail.start {
                return trail.sample(t);
            }
        }
        let phase = crawler_path(i, t).1;
        (opening(i, phase), phase, [0.; 2])
    }

    pub(super) fn anchor(&self, i: usize, phase: f32) -> Contact {
        if let Some(trail) = &self.trail {
            let mut trail = trail.borrow_mut();
            if phase >= trail.origin {
                return trail.anchor(phase);
            }
        }
        opening(i, phase)
    }
}

#[derive(Clone, Copy)]
struct Stop {
    hold: f32,
    bend: [f32; 2],
}

#[derive(Clone, Copy)]
struct Span {
    start: f32,
    from: Contact,
    turn: f32,
    speed: f32,
    exit: f32,
    duration: f32,
    stop: Stop,
}

impl Span {
    fn end(self) -> f32 {
        self.start + self.duration + self.stop.hold
    }
    fn at(self, u: f32) -> Contact {
        let (s, c) = (self.turn * u).sin_cos();
        let f = self.from.forward;
        let side = f.cross(V::UP);
        let delta = if self.turn.abs() < 1e-5 {
            f * (u * LENGTH)
        } else {
            (f * s + side * (1. - c)) * (LENGTH / self.turn)
        };
        Contact {
            point: self.from.point + delta,
            forward: (f * c + side * s).unit(),
        }
    }

    fn progress(self, t: f32) -> f32 {
        // Integrate the eased change of speed. A stop has zero velocity
        // at both ends of its dwell, while the feelers keep their clock.
        let u = ((t - self.start) / self.duration).clamp(0., 1.);
        let ramp = u * u * u * (1. - 0.5 * u);
        ((self.speed * u + (self.exit - self.speed) * ramp) * self.duration / LENGTH).clamp(0., 1.)
    }
}

struct Trail {
    id: usize,
    start: f32,
    origin: f32,
    stones: Vec<V>, // y is prominence above the local substrate
    spans: VecDeque<Span>,
    first: usize,
    last_stop: usize,
    interest: Option<V>,
    redirect: f32,
    switch_at: usize,
}

impl Trail {
    fn new(id: usize, bed: &Bed) -> Self {
        // Preserve the specimen's opening crossing and the two established
        // encounters over sand. The other walkers disperse immediately.
        let start = match id {
            0 => 16.,
            2 => 38.,
            _ => 1.2,
        };
        Self {
            id,
            start,
            origin: crawler_path(id, start).1,
            stones: bed.landmarks(),
            spans: VecDeque::new(),
            first: 0,
            last_stop: 0,
            interest: None,
            redirect: 0.,
            switch_at: 0,
        }
    }

    fn rewind(&mut self) {
        self.spans.clear();
        self.first = 0;
        self.last_stop = 0;
        self.interest = None;
        self.redirect = 0.;
        self.switch_at = 0;
    }

    fn sample(&mut self, t: f32) -> (Contact, f32, [f32; 2]) {
        // Keep older samples available for the preceding planted feet.
        if self.first > 0 && t < self.spans[2].start {
            self.rewind();
        }
        while self.spans.back().is_none_or(|s| t >= s.end()) {
            self.extend();
        }
        let j = self.spans.partition_point(|s| s.end() <= t);
        let span = self.spans[j];
        let u = span.progress(t);
        let phase = self.origin + ((self.first + j) as f32 + u) * PHASE;
        let weight = ease((u - 0.42) / 0.58) * ease((span.end() - t) / 0.48);
        (
            self.contact(self.first + j, u),
            phase,
            span.stop.bend.map(|b| b * weight),
        )
    }

    fn anchor(&mut self, phase: f32) -> Contact {
        let d = (phase - self.origin) / PHASE;
        let index = d.floor() as usize;
        self.contact(index, d.fract())
    }

    fn contact(&mut self, index: usize, u: f32) -> Contact {
        if self.first > 0 && index <= self.first {
            self.rewind();
        }
        while index + 1 >= self.first + self.spans.len() {
            self.extend();
        }
        let j = index - self.first;
        let span = self.spans[j];
        let mut p = span.at(u);
        // Average heading over one stride on either side of the joint.
        // This rounds the angular velocity change without moving the path.
        let bend = if u < 0.5 {
            if index == 0 {
                0.
            } else {
                span.turn - self.spans[j - 1].turn
            }
        } else {
            self.spans[j + 1].turn - span.turn
        };
        let correction = bend * (0.38 - u.min(1. - u)).max(0.).powi(2) / (4. * 0.38);
        let (s, c) = correction.sin_cos();
        p.forward = p.forward * c + p.forward.cross(V::UP) * s;
        p
    }

    fn extend(&mut self) {
        let i = self.id;
        let n = self.first + self.spans.len();
        let mut rng = Rng::new(0xade + i as u64 * 14673 + n as u64 * 7919);
        let (start, from, speed, old) = match self.spans.back() {
            Some(s) => (s.end(), s.at(1.), s.exit, s.turn),
            None => {
                let phase = crawler_path(i, self.start - 0.02).1;
                (
                    self.start,
                    opening(i, self.origin),
                    (self.origin - phase) * RADIUS / 0.02,
                    PHASE,
                )
            }
        };
        let patience = [0.68, 0.13, 0.53, 0.86, 0.28, 0.71, 0.05, 0.44][i];
        let mut span = Span {
            start,
            from,
            turn: 0.,
            speed,
            exit: 0.,
            duration: 0.,
            stop: Stop {
                hold: 0.,
                bend: [0.; 2],
            },
        };
        let size = 1. - (i % 3) as f32 * 0.12;
        let wander = rng.range(-0.65, 0.65);
        span.turn = if n == 0 {
            PHASE
        } else {
            self.choose_turn(span, old, wander, size, patience)
        };
        let next = span.at(1.);
        let mut exit = (0.020 - 0.005 * patience) * rng.range(0.72, 1.11);
        exit *= 1. - 0.22 * ease(span.turn.abs() / 0.54);
        let focus = self.inspect(n, next, size);
        let since = n - self.last_stop;
        if since >= 3 && (focus.is_some() || since as f32 > rng.range(5., 12.) - patience * 3.) {
            span.stop.hold = rng.range(0.8, 1.95) + patience * rng.range(0.8, 3.3);
            self.interest = focus.map(|(rock, _)| rock);
            if let Some((_, z)) = focus {
                let arm = usize::from(z > 0.);
                span.stop.bend[arm] = ((z.abs() - 0.027) / 0.021).clamp(-0.73, 0.41);
            }
            self.last_stop = n;
            exit = 0.;
        }
        span.exit = exit;
        span.duration = 2. * LENGTH / (speed + exit);
        if self.spans.len() >= HISTORY {
            self.spans.pop_front();
            self.first += 1;
        }
        self.spans.push_back(span);
    }

    fn inspect(&self, n: usize, next: Contact, size: f32) -> Option<(V, f32)> {
        // Inspect only features within the fan of the anterior antennae.
        let mut nearest = 0.;
        let mut focus = None;
        for &rock in &self.stones {
            if self.interest == Some(rock) && n - self.last_stop < 12 {
                continue;
            }
            let q = (rock - next.point) / size;
            let x = q.dot(next.forward);
            let z = q.dot(next.forward.cross(V::UP));
            if !(0.047..0.084).contains(&x) || z.abs() > 0.044 {
                continue;
            }
            let score = rock.1 / (0.01 + (x - 0.067).abs() + (z.abs() - 0.022).abs());
            if score > nearest {
                nearest = score;
                focus = Some((rock, z));
            }
        }
        focus
    }

    fn choose_turn(
        &mut self,
        mut span: Span,
        old: f32,
        wander: f32,
        size: f32,
        patience: f32,
    ) -> f32 {
        let i = self.id;
        let n = self.first + self.spans.len();
        let from = span.from;
        let center = crawler_center(i);
        let divider = if i < 2 {
            (crawler_center(1 - i) - center).unit()
        } else {
            V::default()
        };
        // When a run bends repeatedly to one side, cut through the
        // interior and take the other tangent instead of tracing laps.
        let recent: f32 = self.spans.iter().rev().take(12).map(|s| s.turn).sum();
        if self.redirect == 0. && n >= self.switch_at + 6 && recent.abs() > 3.1 {
            self.redirect = recent.signum();
        }
        let offset = from.point - center;
        if self.redirect != 0. && (offset + from.forward * 0.032).len() < 0.046 {
            self.switch_at = n;
            self.redirect = 0.;
        }
        let change = self.switch_at > 0 && n < self.switch_at + 5;
        let target = if change {
            -self.spans[self.switch_at - self.first - 1].turn.signum() * 0.56
        } else {
            self.redirect * 0.675
        };
        let mut best = f32::INFINITY;
        let mut chosen = 0.;
        for k in -5..=5 {
            let turn = k as f32 * 0.135;
            span.turn = turn;
            let mut cost = 1.1 * (turn - old).powi(2)
                + 0.77 * (turn - wander).powi(2)
                + if change || self.redirect != 0. {
                    5.8 * (turn - target).powi(2)
                } else {
                    0.
                };
            let ahead = span.at(3.).point;
            // Avoid re-treading the most recently investigated patches.
            for last in self.spans.iter().rev().skip(3).take(17).step_by(2) {
                cost += 0.35 * ease(1. - (last.from.point - ahead).len() / 0.062);
            }
            for step in [1., 2., 3., 4.] {
                let p = span.at(step).point;
                let radius = if i < 2 { 0.094 } else { 0.113 };
                cost += ((p - center).len() - radius).max(0.).powi(2) * 3300.;
                cost += ((p - center).dot(divider) - 0.057).max(0.).powi(2) * 16000.;
                for &rock in &self.stones {
                    let d2 = (rock.0 - p.0).powi(2) + (rock.2 - p.2).powi(2);
                    if d2 > 0.065 * 0.065 {
                        continue;
                    }
                    // A low chip can be straddled. For a tall crest the
                    // most interesting place is just beside the obstacle.
                    let d = d2.sqrt();
                    let high = ease((rock.1 / size - 0.0034) / 0.0021);
                    cost += high * 3.2 * ease((0.037 * size - d) / 0.018);
                    if self.interest != Some(rock) {
                        let target = (0.012 + 0.025 * high) * size;
                        cost -= (0.09 + 0.12 * patience) * ease(1. - (d - target).abs() / 0.024);
                    }
                }
            }
            if cost < best {
                best = cost;
                chosen = turn;
            }
        }
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_without_stones_the_trail_changes_direction_and_can_be_replayed() {
        let mut trail = Trail::new(1, &Bed::default());
        let first = trail.sample(55.).0;
        for _ in 0..500 {
            trail.extend();
            let span = *trail.spans.back().unwrap();
            assert!((span.at(1.).point - crawler_center(1)).len() < 0.15);
            assert!(span.duration > 0. && span.exit < 0.023);
            assert_eq!(span.stop.hold > 0., span.exit == 0.);
        }
        assert_eq!(trail.spans.len(), HISTORY);
        assert!(trail.spans.iter().any(|s| s.turn > 0.35));
        assert!(trail.spans.iter().any(|s| s.turn < -0.35));
        assert!(trail.spans.iter().any(|s| s.stop.hold > 1.));
        let replay = trail.sample(55.).0;
        assert_eq!(first.point, replay.point);
        assert_eq!(first.forward, replay.forward);
    }

    #[test]
    fn on_return_the_near_antenna_explores_the_chip_before_a_turn() {
        let stones = crate::street::drift(&mut crate::Mesh::default());
        let mut trail = Trail::new(0, &Bed::new(0, &stones));
        let (at, phase, bend) = trail.sample(41.25);
        let rock = trail.stones[0];
        let q = rock - at.point;
        assert!((0.047..0.084).contains(&q.dot(at.forward)));
        assert!(q.dot(at.forward.cross(V::UP)) > 0.);
        assert!(bend[0] == 0. && bend[1].abs() > 0.1);
        let (still, same, _) = trail.sample(42.25);
        assert_eq!(at.point, still.point);
        assert_eq!(phase, same);
        let (past, _, released) = trail.sample(50.5);
        // Round the chip, leaving its crest behind the midline of the body.
        assert!(past.forward.dot(at.forward) < 0.5);
        assert!((rock - past.point).dot(past.forward) < 0.);
        for tick in 0..=75 {
            let (p, _, _) = trail.sample(43. + tick as f32 * 0.1);
            let d = p.point - rock;
            assert!(d.0.hypot(d.2) > 0.022);
        }
        assert_eq!(released, [0.; 2]);
    }
}
