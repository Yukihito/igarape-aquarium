use super::{Head, Pose, Spine, V, ease};
use crate::four;

// The turn is driven by the comb on the tail side folding first. The
// other comb follows, holding the head out while the tail is presented.
// Times are animation choices, in seconds since actual interception.
const CONTACT: f32 = 0.72;
const GULP: f32 = CONTACT + 0.095;
const END: f32 = GULP + 0.105;
const MOUTH: V = V(0.123, -0.0206, 0.);

fn stroke(age: f32, start: f32, end: f32) -> f32 {
    ease((age - start) / (end - start))
}

pub(super) fn draw(age: f32, tail_side: f32) -> [f32; 2] {
    [-1., 1.].map(|side| {
        let lead = side == tail_side;
        let tuck = if lead {
            stroke(age, 0.175, 0.39)
        } else {
            stroke(age, 0.345, 0.56)
        };
        let yield_back = stroke(age, 0.45, 0.54) * (1. - stroke(age, 0.56, 0.675));
        let press = stroke(age, 0.57, CONTACT) + 0.28 * stroke(age, CONTACT, GULP);
        (0.91 * tuck - (if lead { 0.15 } else { 0.07 }) * yield_back + 0.32 * press)
            * (1. - stroke(age, GULP, 1.055))
    })
}

// The final channel drives both the oral rim and the exposed length in
// Metal. Stop briefly with the tail just inside, then take the rest in
// one short pulse. There is no suction across open water.
fn progress(age: f32) -> f32 {
    if age < CONTACT {
        age / CONTACT
    } else {
        1. + 0.13 * stroke(age, CONTACT, CONTACT + 0.054) + 0.87 * stroke(age, GULP, END)
    }
}

#[derive(Clone, Copy, Default)]
pub(in crate::life) enum Prey {
    #[default]
    Hidden,
    Swimming(V, V),
    Held {
        age: f32,
        hit: V,
        heading: V,
        tail_side: f32,
    },
}

impl Prey {
    fn pose(self, p: &Pose, spine: &Spine) -> (V, V, f32) {
        match self {
            Self::Hidden => (V::default(), V(1., 0., 0.), -1.),
            Self::Swimming(q, dir) => (q, dir, 0.),
            Self::Held {
                age,
                hit,
                heading,
                tail_side,
            } => {
                if age >= END {
                    return Self::Hidden.pose(p, spine);
                }
                let head = Head::new(p, spine);
                let [left, right] = spine.hooks();
                let wrap = stroke(age, 0., 0.074);
                let axis = (left - right) * tail_side;
                // A bar across the two moving tips. Their difference in
                // reach turns the trapped animal, even during the recoil.
                let across = (head.forward * axis.0 + head.up * axis.1 + head.side * axis.2).unit();
                // Keep the tip below the raised plates while sliding,
                // then lift it into the aperture as the combs close.
                let seat = stroke(age, 0.56, CONTACT);
                let out = (head.forward
                    - head.up * (0.085 + 0.14 * seat)
                    - head.side * (0.19 * tail_side))
                    .unit();
                let pivot = stroke(age, 0.30, 0.57);
                let dir = heading.lerp(across, wrap).lerp(out, pivot).unit();
                let grip = head.at((left + right) * 0.5 + V(-0.003, 0.0015, 0.));
                // Slide through the grip toward the head end. The tail
                // stalls short of the cone until the second inward push.
                let slide = 0.009 * stroke(age, 0.32, 0.49) - 0.002 * stroke(age, 0.49, 0.56);
                let carried = grip - dir * (slide * head.size);
                let seated = head.at(MOUTH) + out * (0.017 * head.size);
                let q = hit.lerp(carried, wrap).lerp(seated, seat);
                (q, dir, progress(age))
            }
        }
    }

    // Three small swimmers share the last 80 bytes of the <=4 KiB
    // constant block. Match the material 37 branch of deform().
    pub(in crate::life) fn pack(self, id: usize, p: &Pose, spine: &Spine, out: &mut Pose) {
        let (q, dir, feed) = self.pose(p, spine);
        let slot = match id {
            0 => &mut out.center,
            1 => &mut out.attitude,
            _ => &mut out.breathing,
        };
        *slot = four(q, feed);
        out.pelvic[id] = dir.2.atan2(dir.0);
        out.gaze[id] = dir.1.atan2(dir.0.hypot(dir.2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{Alarms, hunt::Pass};

    #[test]
    fn tail_side_leads_then_both_combs_press_before_the_gulp() {
        for side in [-1., 1.] {
            let [left, right] = draw(0.33, side);
            assert!((right - left) * side > 0.6);
            assert!(draw(CONTACT, side).iter().all(|&d| d > 1.));
            assert_eq!(draw(1.06, side), [0.; 2]);
        }
        assert_eq!(progress(CONTACT), 1.);
        assert_eq!(progress(CONTACT + 0.06), progress(GULP));
        assert!(progress(GULP) < 1.15 && progress(GULP + 0.10) > 1.98);
        assert_eq!(progress(END), 2.);
    }

    #[test]
    fn on_either_approach_only_the_tail_reaches_the_inlet() {
        let alarms = Alarms::default();
        let mut sides = [false; 2];
        for id in 0..3 {
            let mut last = None;
            for i in 0..360 {
                let Some(pass) = Pass::near(id, i as f32) else {
                    continue;
                };
                if last == Some(pass.at) {
                    continue;
                }
                last = Some(pass.at);
                if pass.sighting().is_none() || !pass.caught() {
                    continue;
                }
                sides[usize::from(pass.side > 0.)] = true;
                for j in 0..=60 {
                    let age = 0.45 + j as f32 / 120.;
                    let t = pass.at + age;
                    let (p, look) = alarms.pose(id, t);
                    let spine = Spine::new(id, t, &p, look);
                    let head = Head::new(&p, &spine);
                    let (q, dir, phase) = look.prey.pose(&p, &spine);
                    if age >= END {
                        assert!(phase < 0.);
                        continue;
                    }
                    let mouth = head.at(MOUTH);
                    let tail = q - dir * (0.017 * head.size);
                    assert!(dir.dot(head.forward) > 0.);
                    if age < CONTACT {
                        assert!(phase < 1.);
                    } else {
                        assert!((tail - mouth).len() < 1e-5);
                        assert!((q - mouth).dot(dir) > 0.);
                    }
                }
            }
        }
        assert_eq!(sides, [true, true]);
    }
}
