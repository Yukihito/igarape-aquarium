use super::{Head, Pose, Spine, V, ease};
use crate::four;

#[derive(Clone, Copy, Default)]
pub(in crate::life) enum Prey {
    #[default]
    Hidden,
    Swimming(V, V),
    Held(f32, V, V),
}

impl Prey {
    fn pose(self, p: &Pose, spine: &Spine) -> (V, V, f32) {
        match self {
            Self::Hidden => (V::default(), V(1., 0., 0.), -1.),
            Self::Swimming(q, dir) => (q, dir, 0.),
            Self::Held(age, hit, heading) => {
                if age >= 1.17 {
                    return Self::Hidden.pose(p, spine);
                }
                let head = Head::new(p, spine);
                let [left, right] = spine.hooks();
                let wrap = ease(age / 0.074);
                let grip = head.at((left + right) * 0.5 + V(-0.004, 0.003, 0.));
                let turn = ease((age - 0.21) / 0.48);
                let feed = (-head.forward + head.up * 0.36).unit();
                let across = head.side * heading.dot(head.side).signum();
                let dir = heading.lerp(across, wrap).lerp(feed, turn).unit();
                // Slide between the shafts. Only take the last few mm by
                // suction, once the leading end touches the oral cone.
                let mouth = head.at(V(0.123, -0.021, 0.));
                let place = ease((age - 0.39) / 0.38);
                let q = hit
                    .lerp(grip, wrap)
                    .lerp(mouth - feed * (0.017 * head.size), place)
                    - head.up * (0.008 * place * (1. - place));
                // 0..1 twists the flank into the grasp, 1..2 feeds
                // the exposed length through the aperture.
                (q, dir, ease(age / 0.28) + ease((age - 0.77) / 0.40))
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
