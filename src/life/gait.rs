//! A seekable swimming cycle. Route time measures progress along the
//! submerged path. The flap train has its own clock, even at near rest.
use super::{HOLLOWS, PI, V, swim, velocity};

pub(super) fn ease(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Integral of smoothstep over [-width, width], with unit slope afterwards.
fn ramp(x: f32, width: f32) -> f32 {
    let u = ((x + width) / (2. * width)).clamp(0., 1.);
    width * u.powi(3) * (2. - u) + (x - width).max(0.)
}

pub(super) fn route_rate(i: f32) -> f32 {
    0.277 - 0.041 * i
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Swimmer {
    pub center: V,
    pub size: f32,
    pub forward: V,
    pub route: f32,
    pub phase: f32,
    pub speed: f32,
    pub pitch: f32,
    pub trim: f32,
    pub power: [f32; 4],
    pub span: f32,
    pub steering: Steering,
    pub settle: f32,
}

struct Stroke {
    route: f32,
    pace: f32,
    settle: f32,
    pitch: f32,
    phase: f32,
    phase_rate: f32,
    span: f32,
    effort: f32,
}

pub(super) struct Pause {
    pub middle: f32,
    pub half: f32,
    before: f32,
    after: f32,
}

const PAUSES: [f32; 3] = [5.4, 6.2, 4.8];

pub(super) fn period(index: usize) -> f32 {
    4. * PI / route_rate(index as f32) + PAUSES[index]
}

pub(super) fn pause(index: usize, t: f32) -> Pause {
    let i = index as f32;
    // Once per long circuit pass just above the sand opposite the lip.
    // Integrating the slowdown keeps forward drift positive, and leaves
    // the path continuous across circuit boundaries in both directions.
    let rate = route_rate(i);
    let sand = ([1.5, 3.5, 3.5][index] * PI - i * 4.53 - 0.25) / rate;
    let pause = PAUSES[index];
    let period = period(index);
    let dt = t - sand - pause * 0.5;
    let lap = (dt / period).round();
    // Vary the stopping point within the sheltered stretch of sand.
    Pause {
        middle: sand + pause * 0.5 + lap * period + 0.52 * (lap * (2.37 + 0.57 * i)).sin(),
        half: pause * 0.5 / 0.95,
        before: lap * pause,
        after: (lap + 1.) * pause,
    }
}

fn stroke(index: usize, t: f32) -> Stroke {
    let i = index as f32;
    let Pause {
        middle,
        half,
        before,
        after,
    } = pause(index, t);
    let local = t - middle;
    let enter = local + half;
    let leave = local - half;
    let lost = if leave >= 1.2 {
        after
    } else {
        before + 0.95 * (ramp(enter, 1.2) - ramp(leave, 1.2))
    };
    let quiet = |lead| ease((enter + lead + 1.2) / 2.4) * ease((1.2 - leave - lead) / 2.4);
    let settle = ease((enter + 2.1) / 3.1) * ease((2.1 - leave) / 3.1);
    let base = t - lost;

    // A few stronger strokes precede the fastest part of each run.
    // Cut propulsion while still moving, then coast as speed falls.
    let drift = 0.42 * base + i;
    let tempo = 0.99 + 0.057 * i;
    let rhythm = tempo * base + 0.46 * drift.sin() + 2.1 * i;
    let route = base + 0.29 * rhythm.sin();
    let base_rate = 1. - 0.95 * quiet(0.);
    let rhythm_rate = (tempo + 0.46 * 0.42 * drift.cos()) * base_rate;
    let pace = base_rate + 0.29 * rhythm.cos() * rhythm_rate;
    let phase_rate =
        2.55 + (3.62 + 0.31 * i) * base_rate + 0.88 * (rhythm + 0.75).cos() * rhythm_rate;
    let glide = ease(((rhythm - 1.65).cos() - 0.30) / 0.54);
    let drive = (0.78 + 0.19 * (rhythm + 0.85).cos()) * (1. - 0.95 * glide);

    // A small corrective pulse while hovering. Start the departing
    // stroke at the front before the centre of mass accelerates.
    let trim = 0.066 + 0.143 * ease(((2.28 * t + i).sin() - 0.45) / 0.55);
    let rest = quiet(0.68);
    // Dip on approach, level off, then lift the head as the first
    // strong stroke reaches the trunk. Small trim corrections lag the flap.
    let pitch = 0.30 * settle * (1. - settle) * local.signum()
        + 0.014 * settle * (2.28 * t + i - 0.7).sin();
    let launch = ease((leave + 2.) / 1.4) * ease((1.5 - leave) / 1.5);
    let effort = drive.max(0.94 * launch) * (1. - rest) + trim * rest;
    let phase = 2.55 * t + (3.62 + 0.31 * i) * base + 0.88 * (rhythm + 0.75).sin();
    let span = 7.65 + 0.54 * (rhythm - 0.7).sin() + 0.36 * (0.73 * t + i).sin();
    Stroke {
        route,
        pace,
        settle,
        pitch,
        phase,
        phase_rate,
        span,
        effort,
    }
}

// Reconstruct recent work from the motor program, including glides
// and the quiet part of each pause. Fixed lookback, even after a seek.
pub(super) fn workload(id: usize, t: f32) -> f32 {
    (0..10)
        .map(|k| stroke(id, t - 0.7 * k as f32).effort.powi(2))
        .sum::<f32>()
        * 0.1
}

// Signed heading change across roughly one beat. Positive means the
// +Z flank is inside. Looking ahead lets the lobes initiate the turn
// before the trajectory bends, without state that would break seeking.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Steering {
    pub now: f32,
    pub ahead: f32,
}

impl Steering {
    fn sample(index: usize, t: f32, s: &Stroke) -> Self {
        let demand = |s: &Stroke| {
            let a = velocity(index, s.route - 0.54);
            let b = velocity(index, s.route + 0.54);
            let angle = b.cross(a).1.atan2(a.0 * b.0 + a.2 * b.2);
            (1.14 * angle * s.pace).tanh()
        };
        Self {
            now: demand(s),
            ahead: demand(&stroke(index, t + 0.78)),
        }
    }

    // Match deform() in assets/shaders/animal_pose.h. The change in timing travels aft.
    // A phase lead accelerates the outer stroke on entry, then gives
    // the returning inner stroke the lead as the animal straightens.
    fn command(self, u: f32) -> f32 {
        self.ahead + (self.now - self.ahead) * u
    }

    pub fn offset(self, u: f32, side: f32) -> f32 {
        side * (0.10 - 1.28 * self.command(u))
    }

    pub fn bank(self) -> f32 {
        0.094 * self.now * self.now.abs()
    }
}

pub(super) fn phase(id: usize, t: f32) -> f32 {
    stroke(id, t).phase
}

pub(super) fn wave_phase(index: usize, t: f32, u: f32, side: f32) -> f32 {
    let s = stroke(index, t);
    s.phase - s.span * u + Steering::sample(index, t, &s).offset(u, side)
}

// Four stations along the mantle, interpolated just as in deform().
// The last wave continues aft after the front lobes have relaxed.
pub(super) fn effort(p: &Swimmer, u: f32, side: f32) -> f32 {
    let x = u * 3.;
    let j = (x as usize).min(2);
    let a = p.power[j];
    let power = a + (p.power[j + 1] - a) * (x - j as f32);
    let steering = p.steering;
    let turn = side * (steering.command(u) + p.trim);
    let outer = ease((-turn - 0.12) / 0.67);
    let inner = ease((turn - 0.12) / 0.65);
    // Release the inner bank early on exit, braking yaw before the
    // fan levels out. The next strong stroke uses both sides together.
    let recovery = ease((side * (steering.now - steering.ahead) - 0.04) / 0.34);
    let fold = inner * (1. - 0.85 * recovery);
    power + (1.10 - power) * 0.91 * outer - 0.97 * power * fold
}

// Nominal patrol commands. The wake and the impulse filter read these
// without recursively sampling a swimmer or advancing a second clock.
fn motor(index: usize, t: f32, s: &Stroke) -> Swimmer {
    let steering = Steering::sample(index, t, s);
    let power = std::array::from_fn(|j| {
        let drive = if j == 0 {
            s.effort
        } else {
            stroke(index, t - 0.36 * j as f32).effort
        };
        drive.max(0.65 * steering.now.abs())
    });
    Swimmer {
        steering,
        power,
        span: s.span,
        phase: s.phase,
        ..Swimmer::default()
    }
}

#[derive(Default, Clone, Copy)]
struct Load {
    push: f32,
    turn: f32,
}

// Use the two travelling waves from deform(), including their different
// phase gradients in a bend. Approximate swept area with three strips.
// Signed, saturating response: synchronous blades move water but hardly
// advance; reversing the wave reverses the contribution to propulsion.
fn load(p: &Swimmer) -> Load {
    let flank = |side: f32| {
        let lag = p.span + p.steering.offset(0., side) - p.steering.offset(1., side);
        let wave = (lag / 3.9).tanh();
        let area = 0.26 * effort(p, 0.20, side).powi(2)
            + 0.50 * effort(p, 0.41, side).powi(2)
            + 0.24 * effort(p, 0.64, side).powi(2);
        wave * area
    };
    let minus = flank(-1.);
    let plus = flank(1.);
    Load {
        push: 0.5 * (minus + plus),
        turn: minus - plus,
    }
}

// Sightings, wakes and the camera repeatedly ask for the same commands.
// This is memoization of a pure function only:
// no playback history, no allocation, no dependence on frame ordering.
const STEP: f32 = 0.375;
#[derive(Clone, Copy, Default)]
struct Command {
    lead: f32,
    yaw: f32,
    drive: f32,
}

fn command(index: usize, tick: i32) -> Command {
    // Cover the memory window for crawler sightings, including lookback.
    const SLOTS: usize = 64;
    type Entry = std::cell::Cell<Option<(i32, Command)>>;
    thread_local! {
        static SAMPLES: [[Entry; SLOTS]; HOLLOWS.len()] =
            const { [const { [const { Entry::new(None) }; SLOTS] }; HOLLOWS.len()] };
    }
    SAMPLES.with(|samples| {
        let slot = &samples[index][tick as usize % SLOTS];
        if let Some((key, value)) = slot.get()
            && key == tick
        {
            return value;
        }
        let at = STEP * tick as f32;
        let s = stroke(index, at);
        let f = load(&motor(index, at, &s));
        let active = (1. - s.settle).powi(2);
        // Spend the outside stroke steering rather than gaining speed.
        let value = Command {
            lead: active * (0.15 * (f.push - 0.48) - 0.115 * f.turn * f.turn),
            yaw: active * 0.095 * f.turn,
            drive: active * f.push,
        };
        slot.set(Some((tick, value)));
        value
    })
}

#[derive(Default)]
struct Response {
    advance: f32,
    rate: f32,
    yaw: f32,
}

// A finite impulse response along the patrol path. Each command gives
// a little lead or lag, then yields back to the navigation clock. The
// cubic spline and its derivative use exactly the same samples, even
// during a seek. It lags the motor by three quarters of a second, independent of fps.
fn response(index: usize, t: f32, front: &Stroke) -> Response {
    let tick = (t / STEP).floor();
    let x = t / STEP - tick;
    let y = 1. - x;
    let weights = [
        x * x * x,
        4. - 6. * y * y + 3. * y * y * y,
        4. - 6. * x * x + 3. * x * x * x,
        y * y * y,
    ];
    let slopes = [
        3. * x * x,
        12. * y - 9. * y * y,
        9. * x * x - 12. * x,
        -3. * y * y,
    ];
    let mut out = Response::default();
    let mut drive = 0.;
    let mut change = 0.;
    for k in 0..4 {
        let sample = command(index, tick as i32 - k as i32);
        let w = weights[k] / 6.;
        let dw = slopes[k] / (6. * STEP);
        out.advance += w * sample.lead;
        out.rate += dw * sample.lead;
        out.yaw += w * sample.yaw;
        drive += w * sample.drive;
        change += dw * sample.drive;
    }
    // First harmonic of the last four beats in the three reference runs:
    // speed crests 0.106..0.111 cycles past the leading phase zero.
    // Integrate the ripple in route units so wake speed follows position.
    let (sin, cos) = (front.phase - 0.69).sin_cos();
    out.advance += 0.024 * drive * sin;
    out.rate += 0.024 * (change * sin + drive * front.phase_rate * cos);
    out
}

pub(super) fn swimmer(index: usize, t: f32) -> Swimmer {
    let pool = HOLLOWS[index];
    let i = index as f32;
    let s = stroke(index, t);
    let response = response(index, t, &s);
    let route = s.route + response.advance;
    let mut center = swim(pool, route, i);
    let low = -pool.depth + 0.065 + 0.002 * (2.28 * t + i).sin();
    center.1 += (low - center.1) * s.settle;

    let v = velocity(index, route);
    let forward = (V(v.0, v.1 * (1. - s.settle) + s.pitch * v.len(), v.2)
        + v.cross(V::UP) * response.yaw)
        .unit();
    Swimmer {
        center,
        size: 1. - i * 0.095,
        forward,
        route,
        speed: v.len() * (s.pace + response.rate),
        pitch: s.pitch,
        settle: s.settle,
        ..motor(index, t, &s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::height;

    #[test]
    fn travelling_waves_and_differential_strokes_match_the_tank() {
        let mut p = Swimmer {
            power: [1.; 4],
            ..Default::default()
        };
        assert_eq!(load(&p).push, 0.);
        p.span = 7.65;
        let full = load(&p);
        assert!(full.push > 0.9 && full.turn == 0.);
        p.span = -7.65;
        assert_eq!(load(&p).push, -full.push);
        p.span = 7.65;
        p.steering = Steering {
            now: 0.65,
            ahead: 0.65,
        };
        let inside = load(&p);
        assert!(inside.turn > 0. && inside.push < full.push);
        p.steering = Steering {
            now: -0.65,
            ahead: -0.65,
        };
        assert_eq!(load(&p).turn, -inside.turn);
        assert_eq!(load(&p).push, inside.push);
    }

    #[test]
    fn patrol_timing_is_monotone_and_speed_tracks_the_filtered_position() {
        for id in 0..HOLLOWS.len() {
            let mut last = swimmer(id, 0.);
            let future = swimmer(id, 85.);
            for tick in 1..=3600 {
                let t = tick as f32 / 30.;
                let p = swimmer(id, t);
                assert!(p.route > last.route && p.speed > 0.);
                let dt = 1. / 128.;
                let a = swimmer(id, t - dt);
                let b = swimmer(id, t + dt);
                let speed = velocity(id, p.route).len() * (b.route - a.route) / (2. * dt);
                assert!(
                    (speed - p.speed).abs() < 0.002,
                    "{id} {t}: {speed} vs {}",
                    p.speed
                );
                last = p;
            }
            assert_eq!(future, swimmer(id, 85.));
        }
    }

    #[test]
    fn final_stroke_travels_aft_while_the_body_coasts() {
        let start = swimmer(0, 1.);
        let coast = swimmer(0, 2.);
        let resume = swimmer(0, 2.8);
        assert!(start.power[0] < 0.2 && start.power[3] > 0.7);
        assert!(coast.power.iter().all(|power| *power < 0.2));
        assert!(coast.speed > 0.15 && coast.speed < start.speed);
        assert!(resume.power[0] > 0.55 && resume.power[3] < 0.2);
    }

    #[test]
    fn shelter_above_sand_then_lead_with_the_front_lobes() {
        for id in 0..HOLLOWS.len() {
            let mut duration = 0.;
            for tick in 0..800 {
                let t = tick as f32 * 0.05;
                let p = swimmer(id, t);
                if p.settle > 0.97 && p.speed < 0.012 {
                    let V(x, y, z) = p.center;
                    assert!((0.04..0.09).contains(&(y - height(x, z))));
                    assert!(p.power[3] < 0.4);
                    duration += 0.05;
                } else if duration > 0. {
                    let depart = swimmer(id, t + 0.55);
                    assert!(depart.power[0] > depart.power[3] + 0.3);
                    assert!(swimmer(id, t + 2.).speed > 0.04);
                    break;
                }
            }
            assert!((3.0..8.0).contains(&duration), "swimmer {id}: {duration}");
        }
    }

    #[test]
    fn rudder_banks_toward_the_weaker_flaps() {
        let p = swimmer(0, 5.);
        let inside = p.steering.now.signum();
        assert!(p.steering.now.abs() > 0.7);
        assert!(effort(&p, 0.5, -inside) > 1.4 * effort(&p, 0.5, inside));
    }

    #[test]
    fn outer_stroke_leads_then_the_inside_pauses_and_recovers() {
        let start = swimmer(0, 3.4);
        let turn = swimmer(0, 4.4);
        let exit = swimmer(0, 5.6);
        let coast = swimmer(0, 7.2);
        let inside = turn.steering.now.signum();
        let power = |p: &Swimmer| effort(p, 0.42, inside);
        let rate = |t, side| wave_phase(0, t + 0.1, 0.42, side) - wave_phase(0, t, 0.42, side);
        assert!(start.steering.now.abs() < 0.4);
        assert!(rate(3.4, -inside) > rate(3.4, inside));
        assert!(effort(&start, 0.2, inside) < effort(&start, 0.8, inside));
        assert!(power(&turn) < 0.06 && effort(&turn, 0.42, -inside) > 1.);
        assert!(rate(5.6, inside) > rate(5.6, -inside));
        assert!(power(&exit) > 0.7);
        assert!((power(&coast) - effort(&coast, 0.42, -inside)).abs() < 0.1);
        // Reflect this turn. Either flank can provide the thrust.
        let mut mirror = turn;
        mirror.steering.now *= -1.;
        mirror.steering.ahead *= -1.;
        assert_eq!(power(&turn), effort(&mirror, 0.42, -inside));
        assert_eq!(turn.steering.bank(), -mirror.steering.bank());
    }

    #[test]
    fn progress_and_local_wave_phase_never_reverse_on_a_circuit() {
        for id in 0..HOLLOWS.len() {
            let mut prev = stroke(id, 0.);
            for k in 1..=3000 {
                let t = k as f32 * 0.05;
                let s = stroke(id, t);
                // The wake inverts both travelling waves independently.
                // Each is linear along the body, so check both ends.
                for side in [-1., 1.] {
                    for u in [0., 1.] {
                        assert!(wave_phase(id, t, u, side) > wave_phase(id, t - 0.05, u, side));
                    }
                }
                assert!(s.route > prev.route && s.route - prev.route < 0.07);
                assert!(s.phase > prev.phase);
                assert!(s.phase - s.span > prev.phase - prev.span);
                prev = s;
            }
        }
    }
}
