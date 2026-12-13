//! Observe each simulation step exactly once, independent of the display rate.
use super::Session;
use crate::{Species, aquarium, food, math::shortest, shrimp};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

#[derive(Default)]
struct Turn {
    last: Option<f32>,
    angle: f32,
}
impl Turn {
    // Report signed quarter turns. Short reversals cancel, crossing ±π does
    // not create a spurious revolution, and an overshoot is retained.
    fn sample(&mut self, heading: f32) -> Option<&'static str> {
        let last = self.last.replace(heading)?;
        self.angle += shortest(heading - last);
        let quarter = std::f32::consts::FRAC_PI_2;
        if self.angle >= quarter {
            self.angle -= quarter;
            Some("turn+90")
        } else if self.angle <= -quarter {
            self.angle += quarter;
            Some("turn-90")
        } else {
            None
        }
    }
}

impl Session {
    pub fn trace(&mut self, path: &Path, end: f64) -> io::Result<()> {
        let mut out = BufWriter::new(File::create_new(path)?);
        self.write_trace(&mut out, end)?;
        out.flush()
    }
    pub(super) fn write_trace(&mut self, out: &mut impl Write, end: f64) -> io::Result<()> {
        let mut ids = Vec::new();
        for k in Species::ALL {
            for i in 1..=self.state.aquarium.group(k).len() {
                ids.push(format!("{k:?},{i}"));
            }
        }
        for i in 1..=shrimp::COUNT {
            ids.push(format!("Shrimp,{i}"));
        }
        let mut turns: Vec<_> = ids.iter().map(|_| Turn::default()).collect();
        let mut meals = [None; shrimp::COUNT];
        writeln!(
            out,
            "time,event,species,individual,slot,remaining,step_end,x,y,z,yaw"
        )?;
        for tick in 0..=(end * aquarium::RATE) as u64 {
            let t = tick as f64 / aquarium::RATE;
            let step_end = t;
            self.seek(t);
            let aquarium = &self.state.aquarium;
            let n = aquarium.food().visible_count();
            // Events are committed at the end of the previous interval.
            for p in &aquarium.food().pecks {
                writeln!(
                    out,
                    "{t},peck,{:?},{},{},{n},{step_end},,,,",
                    p.kind,
                    p.fish + 1,
                    p.id + 1
                )?;
            }
            for &(kind, i, id) in &aquarium.food().bites {
                writeln!(
                    out,
                    "{t},bite,{kind:?},{},{},{n},{step_end},,,,",
                    i + 1,
                    id + 1
                )?;
            }
            for (i, meal) in aquarium.shrimp_meals().into_iter().enumerate() {
                if meals[i] != meal {
                    if let Some(id) = meals[i] {
                        writeln!(
                            out,
                            "{t},finish,Shrimp,{},{},{n},{step_end},,,,",
                            i + 1,
                            id + 1
                        )?;
                    }
                    if let Some(id) = meal {
                        writeln!(
                            out,
                            "{t},grasp,Shrimp,{},{},{n},{step_end},,,,",
                            i + 1,
                            id + 1
                        )?;
                    }
                    meals[i] = meal;
                }
            }
            for (i, turn) in turns.iter_mut().enumerate() {
                let pose = self.state.poses[i];
                let yaw = pose.attitude[0];
                if let Some(event) = turn.sample(yaw) {
                    let [x, y, z, _] = pose.center;
                    writeln!(out, "{t},{event},{},,{n},,{x},{y},{z},{yaw}", ids[i])?;
                }
            }
        }
        self.seek(end);
        let n = self.state.aquarium.food().visible_count();
        for (i, id) in ids.iter().enumerate() {
            let pose = self.state.poses[i];
            let [x, y, z, _] = pose.center;
            let yaw = pose.attitude[0];
            writeln!(out, "{end},pose,{id},,{n},,{x},{y},{z},{yaw}")?;
        }
        for (i, grain) in self.state.poses[ids.len()..]
            .iter()
            .take(food::SLOTS)
            .enumerate()
        {
            let [x, y, z, radius] = grain.center;
            if radius > 0. {
                let owner = meals
                    .iter()
                    .position(|&slot| slot == Some(i))
                    .map_or(String::new(), |j| (j + 1).to_string());
                let kind = if owner.is_empty() { "" } else { "Shrimp" };
                writeln!(
                    out,
                    "{end},grain,{kind},{owner},{},{n},,{x},{y},{z},",
                    i + 1
                )?;
            }
        }
        Ok(())
    }
}
