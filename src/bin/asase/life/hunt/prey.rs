use super::{Head, Pose, Spine, V, ease};
use crate::{
    Mesh, four,
    life::{POSE_COUNT, part},
};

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
                (q, dir, ease((age - 0.77) / 0.40))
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

// An imagined soft swimmer, with paired fin folds and dark eye spots.
pub(in crate::life) fn geometry(m: &mut Mesh, id: usize) {
    let offset = m.vertices.len();
    let skin = |tint| part(POSE_COUNT - 1, 37, tint);
    let body = skin(V(0.81, 0.51, 0.29));
    m.patch(16, 28, |u, v| {
        let (s, c) = (u * super::super::TAU).sin_cos();
        let x = 0.034 * (v - 0.5);
        let r = 0.0042 * (4. * v * (1. - v)).sqrt() * (0.48 + 0.91 * v);
        let n = V((v - 0.61) * 0.75, s, c).unit();
        let mut vertex = body.v(V(x, r * s, r * c * 0.78), n, u, v, 0.);
        vertex.tint = body
            .tint
            .lerp(V(0.93, 0.77, 0.49), 0.5 - 0.31 * s + 0.16 * (48. * v).sin());
        vertex
    });
    for side in [-1., 1.] {
        let fringe = skin(V(0.78, 0.72, 0.54));
        m.patch(22, 4, |u, v| {
            let fin = (std::f32::consts::PI * u).sin();
            let p = V(
                -0.016 + u * 0.025 - 0.003 * v * fin,
                -0.0004 * fin,
                side * fin * (0.002 + v * 0.0047),
            );
            fringe.v(p, V::UP, u, v, 0.)
        });
        m.ellipsoid(
            V(0.0115, 0.0015, side * 0.00285),
            V(0.0014, 0.0013, 0.0011),
            skin(V(0.115, 0.08, 0.051)),
            12,
        );
    }
    for v in &mut m.vertices[offset..] {
        v.p = v.p * (1. - 0.095 * id as f32);
        v.motion = id as f32;
    }
}
