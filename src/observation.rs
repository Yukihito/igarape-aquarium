//! Ordered inputs on aquarium time. Paused edits share a timestamp.
mod trace;

use crate::{Lighting, Species, State, View};
use std::{
    fmt,
    fs::File,
    io::{self, Write},
    path::Path,
};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Action {
    Feed,
    Wafer,
    Reset,
    Outside,
    Shrimp(Option<usize>),
    Fish(Species, Option<usize>),
    Step(bool),
    Camera(f32, f32, f32),
    Pan(f32, f32),
    Toggle,
    Ssao(bool),
    Plant(u32),
    ToggleLighting,
    Light(Lighting),
    Mark,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Feed => write!(f, "F"),
            Self::Wafer => write!(f, "G"),
            Self::Outside => write!(f, "V"),
            Self::Reset => write!(f, "R"),
            Self::Shrimp(None) => write!(f, "E"),
            Self::Shrimp(Some(i)) => write!(f, "shrimp {}", i + 1),
            Self::Step(true) => write!(f, "next"),
            Self::Step(false) => write!(f, "prev"),
            Self::Fish(k, n) => {
                write!(f, "fish {}", *k as usize + 1)?;
                if let Some(i) = n {
                    write!(f, " {}", i + 1)?;
                }
                Ok(())
            }
            Self::Camera(x, y, z) => write!(f, "camera {x} {y} {z}"),
            Self::Pan(x, y) => write!(f, "pan {x} {y}"),
            Self::Toggle => write!(f, "O"),
            Self::Ssao(on) => write!(f, "ssao {}", if *on { "on" } else { "off" }),
            Self::Plant(key) => write!(f, "plant {key}"),
            Self::ToggleLighting => write!(f, "L"),
            Self::Light(Lighting::White) => write!(f, "lighting white"),
            Self::Light(Lighting::Evening) => write!(f, "lighting evening"),
            Self::Mark => write!(f, "mark"),
        }
    }
}

fn parse_action(fields: &[&str], state: &State) -> Option<Action> {
    let finite = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite());
    let index = |n: &str, count: usize| {
        let id = n.parse::<usize>().ok()?.checked_sub(1)?;
        (id < count).then_some(id)
    };
    Some(match fields {
        ["F"] => Action::Feed,
        ["G"] => Action::Wafer,
        ["V"] => Action::Outside,
        ["R"] => Action::Reset,
        ["E"] => Action::Shrimp(None),
        ["shrimp", n] => Action::Shrimp(Some(index(n, crate::shrimp::COUNT)?)),
        ["L"] => Action::ToggleLighting,
        ["lighting", name] => Action::Light(Lighting::parse(name)?),
        ["O"] => Action::Toggle,
        ["ssao", "on"] => Action::Ssao(true),
        ["ssao", "off"] => Action::Ssao(false),
        ["plant", key] => Action::Plant(key.parse().ok().filter(|&k| k <= crate::PLANT_COUNT)?),
        ["next"] => Action::Step(true),
        ["prev"] => Action::Step(false),
        ["mark"] => Action::Mark,
        ["pan", x, y] => Action::Pan(finite(x)?, finite(y)?),
        ["camera", dx, dy, zoom] => Action::Camera(finite(dx)?, finite(dy)?, finite(zoom)?),
        ["fish", k] => Action::Fish(Species::from_key(k.parse().ok()?)?, None),
        ["fish", k, n] => {
            let kind = Species::from_key(k.parse().ok()?)?;
            Action::Fish(kind, Some(index(n, state.aquarium.group(kind).len())?))
        }
        _ => return None,
    })
}

fn parse(source: &str, state: &State) -> io::Result<Vec<(f64, Action)>> {
    let mut events = Vec::new();
    let mut last = 0.;
    for (i, line) in source.lines().enumerate() {
        let mut fields = line.split('#').next().unwrap().split_whitespace();
        let Some(t) = fields.next() else { continue };
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "シーンの{}行目の時刻・操作・個体番号を確認してください: {line}",
                    i + 1
                ),
            )
        };
        let time = t
            .parse::<f64>()
            .ok()
            .filter(|t| t.is_finite() && *t >= last && *t <= 86400.)
            .ok_or_else(invalid)?;
        let action = parse_action(&fields.collect::<Vec<_>>(), state).ok_or_else(invalid)?;
        events.push((time, action));
        last = time;
    }
    Ok(events)
}

pub struct Session {
    pub state: State,
    pub ssao: bool,
    initial_ssao: bool,
    initial_lighting: Lighting,
    elapsed: f64,
    events: Vec<(f64, Action)>,
    next: usize,
    recording: Option<File>,
    write_error: Option<io::Error>,
}

impl Session {
    pub fn new(state: State, ssao: bool) -> Self {
        Self {
            initial_lighting: state.lighting,
            state,
            ssao,
            initial_ssao: ssao,
            elapsed: 0.,
            events: Vec::new(),
            next: 0,
            recording: None,
            write_error: None,
        }
    }
    pub fn load(&mut self, path: &Path) -> io::Result<()> {
        self.events = parse(&std::fs::read_to_string(path)?, &self.state)?;
        Ok(())
    }
    pub fn record(&mut self, path: &Path) -> io::Result<()> {
        let mut file = File::create_new(path)?;
        writeln!(file, "# Igarapé 1\n0 {}", Action::Ssao(self.ssao))?;
        writeln!(file, "0 {}", Action::Light(self.state.lighting))?;
        self.recording = Some(file);
        Ok(())
    }
    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }
    pub fn mark(&mut self) -> bool {
        if self.recording.is_none() {
            return false;
        }
        self.input(Action::Mark);
        self.recording.is_some()
    }
    pub fn finish_recording(&mut self) -> io::Result<()> {
        if let Some(err) = self.write_error.take() {
            return Err(err);
        }
        if let Some(mut f) = self.recording.take() {
            writeln!(f, "{} mark", self.state.time)?;
        }
        Ok(())
    }
    pub fn input(&mut self, action: Action) -> u32 {
        if let Some(f) = &mut self.recording
            && let Err(err) = writeln!(f, "{} {action}", self.state.time)
        {
            eprintln!("観察記録を書き込めません: {err}");
            self.write_error = Some(err);
            self.recording = None;
        }
        let s = &mut self.state;
        match action {
            Action::Feed | Action::Wafer => {
                let count = if action == Action::Feed {
                    s.aquarium.feed(s.time) as u32
                } else {
                    if s.view != View::Shrimp || s.exterior.is_some() {
                        s.focus_shrimp();
                    }
                    s.aquarium.feed_shrimp(s.shrimp_index) as u32
                };
                // Newly released grains are visible even while paused.
                s.sample(s.time);
                return count;
            }
            Action::Shrimp(n) => {
                if let Some(id) = n {
                    s.shrimp_index = id;
                }
                s.focus_shrimp();
            }
            Action::Outside => {
                if s.exterior.take().is_none() {
                    s.exterior = Some(Default::default());
                }
            }
            Action::Reset => s.reset(),
            Action::Fish(k, n) => {
                if let Some(id) = n {
                    s.individuals[k as usize] = id;
                }
                s.focus_fish(k);
            }
            Action::Step(next) => {
                if s.exterior.is_none() {
                    s.step_individual(next);
                }
            }
            Action::Plant(key) => s.plant = key,
            Action::Toggle => self.ssao = !self.ssao,
            Action::Ssao(on) => self.ssao = on,
            Action::ToggleLighting => s.lighting = s.lighting.other(),
            Action::Light(mode) => s.lighting = mode,
            Action::Mark => (),
            Action::Pan(x, y) => s.pan(x, y),
            Action::Camera(dx, dy, zoom) => {
                if let Some(camera) = &mut s.exterior {
                    camera.orbit(dx, dy, zoom);
                    return 0;
                }
                if dx != 0. {
                    let yaw = s.yaw - dx * 0.0035;
                    s.yaw = if s.view == View::Tank {
                        yaw.clamp(-0.69, 0.69)
                    } else {
                        crate::math::shortest(yaw)
                    };
                }
                let (low, high, near, far) = match s.view {
                    View::Tank => (-0.07, 0.32, 5.6, crate::TANK_OVERVIEW),
                    View::Shrimp => (0.07, 1.50, 0.44, crate::MAX_CLOSEUP_DISTANCE),
                    View::Fish(_) => (-0.67, 1.0, 0.68, crate::MAX_CLOSEUP_DISTANCE),
                };
                let distance = (s.distance * (zoom * 0.018).exp()).clamp(near, far);
                let zooming = distance != s.distance;
                // Start from the visible pose, including any fraction of
                // a camera tick since the last update.
                if (dy != 0. || zooming)
                    && let Some(subject) = s.subject()
                {
                    let mut follow = s.tracking(&subject);
                    if dy != 0. {
                        s.elevation += follow.take_lift();
                    }
                    s.follow = Some(follow);
                }
                s.distance = distance;
                if zooming && let Some(subject) = s.subject() {
                    s.follow
                        .as_mut()
                        .expect("acquired subject")
                        .reframe(subject.look);
                }
                s.elevation = (s.elevation + dy * 0.0027).clamp(low, high);
            }
        }
        0
    }

    pub fn advance(&mut self, dt: f64) {
        if dt == 0. {
            return;
        }
        self.elapsed += dt;
        // Accumulate unrounded deltas, but remove sub-nanosecond drift at
        // input and simulation boundaries (e.g. 30 draws of 1/30 second).
        self.play_until(((self.elapsed * 1e9).round() / 1e9).max(self.state.time));
    }
    pub fn seek(&mut self, time: f64) {
        if time < self.state.time {
            self.next = 0;
            self.ssao = self.initial_ssao;
            self.state.lighting = self.initial_lighting;
            self.state.reset();
            self.state.individuals = [0; Species::ALL.len()];
            self.state.shrimp_index = 0;
            self.state.aquarium.restart();
            self.state.sample(0.);
        }
        self.elapsed = time;
        self.play_until(time);
    }
    fn play_until(&mut self, time: f64) {
        while let Some(&(at, action)) = self.events.get(self.next) {
            if at > time {
                break;
            }
            self.state.advance_to(at);
            self.input(action);
            self.next += 1;
        }
        self.state.advance_to(time);
    }
}

#[cfg(test)]
mod tests;
