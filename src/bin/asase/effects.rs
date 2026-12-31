//! Distinguish the material we could load, the user's switch, and the
//! effective shader setting. Turning I back on must remember L.
use super::State;
use std::io::{self, Write};

#[derive(Default)]
pub(super) struct Details {
    pub maps: bool,
    pub probes: bool,
    pub micro: bool,
    pub bounce_off: bool,
    pub probes_off: bool,
    pub micro_off: bool,
}

impl Details {
    pub fn bounce(&self) -> bool {
        !self.bounce_off && (self.maps || self.probes)
    }
    pub fn probes(&self) -> bool {
        self.probes && !self.bounce_off && !self.probes_off
    }
    pub fn micro(&self) -> bool {
        self.micro && !self.micro_off
    }
}

impl State {
    pub(super) const FLAGS: &[&str] = &[
        "--no-micro",
        "--no-probes",
        "--no-bounce",
        "--bank-light",
        "--no-grain",
        "--no-spill",
        "--no-adaptation",
        "--no-focus-drift",
        "--no-dof",
    ];
    pub(super) const EFFECTS: &str =
        "paused,grain,spill,adaptation,focus_drift,dof,bounce,maps,probes,micro,probes_requested";

    pub(super) fn write_effects(&self, out: &mut impl Write) -> io::Result<()> {
        let d = &self.details;
        for enabled in [
            self.frozen,
            !self.grain_off,
            !self.spill_off,
            !self.adaptation_off,
            !self.focus_drift_off,
            !self.dof_off,
            d.bounce(),
            d.maps && d.bounce(),
            d.probes(),
            d.micro(),
            !d.probes_off,
        ] {
            write!(out, ",{}", u8::from(enabled))?;
        }
        writeln!(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action::*;

    #[test]
    fn master_mutes_probes_without_forgetting_the_local_switch() {
        let mut s = State::default();
        s.details.maps = true;
        s.details.probes = true;
        s.event(Bounce, 0., 0.);
        assert!(!s.details.probes());
        s.event(Probes, 0., 0.);
        s.event(Bounce, 0., 0.);
        assert!(s.details.bounce() && !s.details.probes());
        s.event(Probes, 0., 0.);
        assert!(s.details.probes());
        s.details.maps = false;
        assert!(s.details.probes());
    }

    #[test]
    fn unavailable_inputs_stay_off_even_if_toggled_twice() {
        let mut s = State::default();
        for _ in 0..2 {
            for key in [Bounce, Probes, Micro] {
                s.event(key, 0., 0.);
            }
            assert!(!s.details.bounce() && !s.details.probes() && !s.details.micro());
        }
    }
}
