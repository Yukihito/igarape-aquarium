//! 朝の浅瀬 — metres, Y up, water surface at zero.
mod capture;
mod observation;
mod report;
mod shader;
mod transfer;
mod visibility;
mod walk;

use abi::{Frame, Pose, Vertex};
use igarape::{abi, four, life, math, mesh, street, tracking};
use math::V;
use mesh::Mesh;
use observation::View;
use std::{
    ffi::{CString, c_char},
    process::ExitCode,
};

include!(concat!(env!("OUT_DIR"), "/layout.rs"));
// A checkout without LFS contains text pointers that include_bytes! would
// otherwise embed successfully, leaving Metal to fail at launch.
const fn texture_png(data: &'static [u8]) -> abi::Png {
    assert!(
        matches!(data, [0x89, b'P', b'N', b'G', 13, 10, 26, 10, ..]),
        "Missing Asase PNG texture. Install Git LFS and run `git lfs pull` before building."
    );
    abi::Png {
        data: data.as_ptr(),
        len: data.len(),
    }
}
const IMAGES: abi::ShoreImages = abi::ShoreImages {
    concrete: texture_png(include_bytes!("../../../assets/asase_concrete.png")),
    zinc: texture_png(include_bytes!("../../../assets/asase_zinc.png")),
    plates: texture_png(include_bytes!("../../../assets/asase_plates.png")),
    asphalt: texture_png(include_bytes!("../../../assets/asase_asphalt.png")),
    silt: texture_png(include_bytes!("../../../assets/asase_silt.png")),
    bark: texture_png(include_bytes!("../../../assets/asase_bark.png")),
    humus: texture_png(include_bytes!("../../../assets/asase_humus.png")),
    danchi: texture_png(include_bytes!("../../../assets/asase_danchi.png")),
    sprigs: texture_png(include_bytes!("../../../assets/asase_sprigs.png")),
    cuticle: texture_png(include_bytes!("../../../assets/asase_cuticle.png")),
    fallen: texture_png(include_bytes!("../../../assets/asase_fallen.png")),
};
const SHADER: &str = concat!(
    shader::animals!(),
    include_str!(concat!(env!("OUT_DIR"), "/shore-materials.metal")),
    include_str!("../../../assets/asase_sky.metal"),
    include_str!("../../../assets/asase.metal"),
);

#[derive(Clone, Copy)]
struct Camera {
    target: V,
    yaw: f32,
    pitch: f32,
    distance: f32,
    follow: Option<usize>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: V(-2.94, -0.025, 0.29),
            yaw: -1.13,
            pitch: 0.486,
            distance: 1.54,
            follow: None,
        }
    }
}

impl Camera {
    const TAN_HALF_FOV: f32 = 0.346;

    fn axes(&self) -> (V, V, V) {
        let (s, c) = self.yaw.sin_cos();
        let (h, v) = self.pitch.sin_cos();
        let right = V(c, 0., s);
        let forward = V(s * v, -h, -c * v);
        (right, right.cross(forward), forward)
    }
    fn move_by(&mut self, x: f32, z: f32) {
        self.follow = None;
        let right = self.axes().0;
        let shift = right * x + V::UP.cross(right) * z;
        self.target.0 = (self.target.0 + shift.0).clamp(-3.98, 3.98);
        self.target.2 = (self.target.2 + shift.2).clamp(-9., 9.);
    }
    fn preset(&mut self, key: u32) {
        *self = match key {
            1 | 2 => Self {
                follow: Some(if key == 1 { 0 } else { life::SWIMMERS }),
                distance: if key == 1 { 0.71 } else { 0.32 },
                pitch: 0.78,
                ..Self::default()
            },
            // The seventh animal turns on exposed sand early in the scene.
            13 => Self {
                follow: Some(life::SWIMMERS + 6),
                distance: 0.32,
                yaw: 0.,
                pitch: 1.45,
                ..Self::default()
            },
            // A waterlogged leaf draped over the chip beside the fourth crawler.
            17 => Self {
                target: V(0.695, -0.20, 1.745),
                pitch: 1.23,
                yaw: 0.73,
                distance: 0.31,
                follow: None,
            },
            3 => Self {
                target: V(-0.4, 0., 0.),
                pitch: 1.18,
                yaw: -0.28,
                distance: 6.6,
                follow: None,
            },
            4 => Self {
                target: V(0., 0., -1.),
                pitch: 0.435,
                yaw: 0.07,
                distance: 4.35,
                follow: None,
            },
            _ => Self::default(),
        };
    }
    fn acquire(&mut self, poses: &[Pose]) {
        if let Some(i) = self.follow {
            let [x, y, z, _] = poses[i].center;
            self.center_on(V(x, y, z));
        }
    }
    fn center_on(&mut self, anchor: V) {
        // Approximate depth for orbit placement. The final aim is refracted
        // from the actual eye position once the orbit is known.
        self.target = V(anchor.0, anchor.1 * 0.72, anchor.2);
    }
}
// Both sticks use a circular dead zone, so very small corrections are
// possible in any direction without drift pulling us off a tracked animal.
fn stick(x: f32, y: f32, dead: f32) -> V {
    let raw = V(x, 0., y);
    let r = raw.len();
    if r <= dead {
        return V::default();
    }
    raw * (((r.min(1.) - dead) / (1. - dead)) / r)
}

#[derive(Default)]
struct Pad {
    movement: V,
    look: V,
    zoom: f32,
}

#[derive(Default)]
struct State {
    camera: Camera,
    visibility: visibility::Visibility,
    walk: Option<walk::Walk>,
    observation: observation::Observation,
    poses: life::Poses,
    alarms: life::Alarms,
    history: life::WakeHistory,
    sediment: life::Sediment,
    touch: life::Touch,
    water: street::shoreline::Waterline,
    time: f64,
    keys: u32,
    pad: Pad,
    wait_for_neutral: bool,
    frozen: bool,
    grain_off: bool,
    spill_off: bool,
    adaptation_off: bool,
    focus_drift_off: bool,
    dof_off: bool,
    focus_distance: f32,
    ring: [f32; 4],
}

type Subject = State;
impl State {
    fn start_view(&mut self, index: u32) {
        self.walk = match index {
            5 => Some(walk::Walk::default()),
            6 => Some(walk::Walk::sky_view()),
            7 => Some(walk::Walk::pole_view()),
            8..=12 | 14..=16 => Some(walk::Walk::verge_view(index)),
            _ => None,
        };
        self.camera.preset(index);
    }

    const APP: &'static str = "asase";
    fn valid_start(view: u32, time: Option<f64>) -> bool {
        view <= 17 && time.is_some()
    }
    fn command(name: &str) -> Option<(u32, usize)> {
        Some(match name {
            "swimmer" => (1, 0),
            "crawler" => (2, 0),
            "pause" => (5, 0),
            "previous" => (6, 0),
            "next" => (7, 0),
            "look" => (8, 2),
            "zoom" => (9, 1),
            "keys" => (11, 1),
            "tap" => (12, 2),
            "walk" => (13, 0),
            "crouch" => (14, 0),
            "stick" => (16, 2),
            _ => return None,
        })
    }
    fn apply_input(&mut self, capture::Input(action, [x, y, _]): capture::Input, _aspect: f32) {
        self.event(action, x, y);
    }
    fn trace(&mut self) -> capture::Trace<'_> {
        let subject = match self.camera.follow.filter(|_| self.walk.is_none()) {
            Some(i) if i < life::SWIMMERS => format!("swimmer-{}", i + 1),
            Some(i) => format!("crawler-{}", i + 1 - life::SWIMMERS),
            None => String::new(),
        };
        capture::Trace {
            mode: if self.walk.is_some() { "walk" } else { "orbit" },
            subject,
            poses: &self.poses,
            waves: self.foot_waves(),
            tap: (self.ring[3] > 0.).then_some(self.ring),
            escaping: self.alarms.escaping(self.time as f32),
            tracks: self.alarms.imprints(),
        }
    }

    // A slight misfocus either side of the sharp plane softens the image.
    // Two slow rhythms and a much smaller fast ripple keep the intervals
    // uneven. Use scene time so pausing and replaying give the same result.
    fn focus_mix(&self) -> f32 {
        if self.focus_drift_off {
            return 0.;
        }
        let t = self.time;
        let slow = 0.55 * (1.42 * t + 0.42).sin() + 0.30 * (2.54 * t + 1.95).sin();
        let ripple = 0.09 * (8.3 * t + 0.4).sin() + 0.06 * (11.8 * t).sin();
        // Keep even coincident peaks inside the filter's interpolation range.
        (1.14 * (slow + ripple).powi(2)).min(1.) as f32
    }

    fn advance(&mut self, dt: f32, aspect: f32) -> Frame {
        if !self.frozen {
            self.time += dt as f64;
        }
        let t = self.time as f32;

        let key = |n: u32| ((self.keys >> n) & 1) as f32;
        let keys = V(key(1) - key(0), 0., key(3) - key(2));
        let input = if self.keys != 0 {
            keys
        } else {
            self.pad.movement
        };
        // Sticks give rates, unlike mouse deltas. Soften the centre for
        // inspecting tiny animals, with a quicker turn near the rim.
        let look = self.pad.look;
        let turn = look * (dt * (0.28 + 0.72 * look.len()));
        if self.pad.zoom != 0. {
            self.event(9, dt * self.pad.zoom * 1.15, 0.);
        }
        self.alarms.advance_encounters(t, &self.touch);
        let walking = self.walk.as_mut().map(|walk| {
            walk.turn(turn.0 * 2.45, -turn.2 * 1.72);
            let view = walk.advance(dt, input, t, self.frozen, &self.water);
            if let Some((source, step)) = view.landing {
                self.alarms.step(source, step.time, step.strength);
            }
            (view, walk.stance())
        });
        self.alarms
            .sample_on_bed(&mut self.poses, t, Some(&mut self.touch));
        let view = if let Some((view, stance)) = walking {
            // Walking has no explicit subject. Meter depth around the sightline.
            // Keep a useful shadow footprint looking down, without sending
            // its centre to infinity when the walker looks at the skyline.
            // Keep the shadow texel size independent of head bob and uneven
            // terrain. Crouching to inspect the water still tightens the map.
            let d = (stance / (-view.forward.1).max(0.23)).clamp(0.62, 4.1);
            View {
                eye: view.eye,
                right: view.right,
                forward: view.forward,
                tan: view.tan,
                center: view.eye + view.forward * d,
                distance: d,
                focus: 0.,
                aspect,
            }
        } else {
            let cam = &mut self.camera;
            cam.yaw += turn.0 * 1.85;
            cam.pitch = (cam.pitch - turn.2 * 1.25).clamp(0.348, 1.55);
            // Focus stays on the animal even while it moves ahead of the
            // centre of the frame. Only automatic translation has inertia.
            let subject = cam.follow.map(|i| {
                let [x, y, z, _] = self.poses.animals[i].center;
                let p = V(x, y, z);
                let anchor = if i < life::SWIMMERS {
                    let elapsed = if self.frozen { 0. } else { dt };
                    self.observation.swim(p, elapsed, cam.distance, aspect)
                } else {
                    p
                };
                cam.center_on(anchor);
                (p, anchor)
            });
            let speed = dt * (cam.distance * 0.64).min(2.2);
            if input != V::default() {
                cam.move_by(speed * input.0, speed * input.2);
            }
            let (right, _, forward) = cam.axes();
            // Stop the orbit at the verge, even when inspecting the opposite kerb.
            let mut d = cam.distance;
            if forward.0.abs() > 0.0001 {
                d = d.min((4.26 + cam.target.0 * forward.0.signum()) / forward.0.abs());
            }
            let mut eye = cam.target - forward * d;
            // The closest zoom and a very shallow viewing angle can otherwise
            // put the lens underwater, especially when tracking a bottom dweller.
            eye.1 = eye.1.max(0.083);
            // Match the apparent depth in worldVertex, especially as the animal
            // descends while viewed at a grazing angle.
            let (focus, aim) = match subject {
                Some((p, anchor)) if cam.follow.is_some() => (
                    observation::apparent(eye, p),
                    observation::apparent(eye, anchor),
                ),
                _ => (cam.target, cam.target),
            };
            let forward = (aim - eye).unit();
            // Keep the focal plane on the apparent, refracted position, even
            // when a transparent fin lets us see the bottom at screen centre.
            View {
                eye,
                right,
                forward,
                tan: Camera::TAN_HALF_FOV,
                center: cam.target,
                distance: d,
                focus: (focus - eye).dot(forward),
                aspect,
            }
        };
        let View {
            eye,
            right,
            forward,
            tan,
            center,
            distance: d,
            focus,
            ..
        } = self.observation.frame(view, dt);
        self.focus_distance = focus;
        let up = right.cross(forward);
        let sun = V(-0.74, 0.65, 0.06).unit();
        // Keep the bloom pass while any part of its angular footprint can
        // reach the frame. Test against the four normalized frustum planes.
        let bloom_cos = 0.962_f32;
        let margin = (1. - bloom_cos * bloom_cos).sqrt();
        let in_band = |axis: V, slope: f32| {
            sun.dot(axis).abs() <= sun.dot(forward) * slope + margin * (1. + slope * slope).sqrt()
        };
        let bloom = in_band(right, tan * aspect) && in_band(up, tan);
        Frame {
            eye_time: four(eye, t),
            right_aspect: four(right, aspect),
            up_tan: four(up, tan),
            forward: four(forward, d),
            // Asase uses light.w for peak film grain RMS in display values.
            light: four(sun, if self.grain_off { 0. } else { 1.65 / 255. }),
            // The shadow map uses just the XZ centre and extent. Reserve Y
            // for sky spill so the existing solar bloom stays independent.
            light_right: [
                center.0,
                f32::from(!self.spill_off),
                center.2,
                (d * 1.28).clamp(1.05, 7.0),
            ],
            light_up: self.ring,
            // The sky renderer fills focus.xy after this call.
            focus: [0., 0., if bloom { bloom_cos } else { 0. }, 0.],
        }
    }
    fn event(&mut self, action: u32, x: f32, y: f32) {
        let cam = &mut self.camera;
        match action {
            13 => self.toggle_walk(),
            14 => {
                if let Some(walk) = &mut self.walk {
                    walk.crouch();
                }
            }
            15 => {
                self.keys = 0;
                self.pad = Pad::default();
                if let Some(walk) = &mut self.walk {
                    walk.stop();
                }
            }
            16 => {
                let movement = stick(x, y, 0.15);
                if movement == V::default() {
                    self.wait_for_neutral = false;
                }
                if !self.wait_for_neutral {
                    self.pad.movement = movement;
                }
            }
            17 => self.pad.look = stick(x, y, 0.14),
            18 => self.pad.zoom = stick(x - y, 0., 0.06).0,
            20 => {
                self.observation = Default::default();
                self.walk = Some(walk::Walk::pole_view());
                self.keys = 0;
            }
            21..=25 => {
                self.observation = Default::default();
                self.walk = Some(walk::Walk::verge_view(action - 13));
                self.keys = 0;
            }
            0 if self.walk.is_some() => {
                self.observation = Default::default();
                self.walk = Some(walk::Walk::default());
                self.keys = 0;
            }
            1 | 2 if self.walk.is_some() => self.inspect(action),
            0..=4 => {
                self.observation.cancel();
                if !matches!(action, 1 | 2) {
                    self.observation.back = None;
                }
                self.walk = None;
                self.keys = 0;
                cam.preset(action);
                cam.acquire(&self.poses.animals);
            }
            5 => self.frozen = !self.frozen,
            26 => self.grain_off = !self.grain_off,
            27 => self.spill_off = !self.spill_off,
            28 => self.adaptation_off = !self.adaptation_off,
            29 => self.focus_drift_off = !self.focus_drift_off,
            30 => self.dof_off = !self.dof_off,
            6 | 7 if self.walk.is_none() => {
                self.observation.cancel();
                if let Some(i) = cam.follow {
                    let (lo, n) = if i < life::SWIMMERS {
                        (0, life::SWIMMERS)
                    } else {
                        (life::SWIMMERS, life::COUNT - life::SWIMMERS)
                    };
                    cam.follow = Some(lo + (i - lo + if action == 6 { n - 1 } else { 1 }) % n);
                    cam.acquire(&self.poses.animals);
                }
            }
            8 => {
                if let Some(walk) = &mut self.walk {
                    walk.turn(x * 0.0026, y * 0.0026);
                } else {
                    cam.yaw += x * 0.005;
                    cam.pitch = (cam.pitch + y * 0.004).clamp(0.348, 1.55);
                }
            }
            9 => {
                if let Some(walk) = &mut self.walk {
                    walk.zoom(x);
                } else {
                    cam.distance = (cam.distance * x.exp()).clamp(0.28, 8.0);
                }
            }
            10 if self.walk.is_none() => cam.move_by(-x * cam.distance, y * cam.distance),
            11 => self.keys = x as u32,
            12 => {
                let f = self.advance(0., self.observation.aspect());
                let vec = |v: [f32; 4]| V(v[0], v[1], v[2]);
                let (r, u, d) = (vec(f.right_aspect), vec(f.up_tan), vec(f.forward));
                let dir = d + (r * x + u * y) * f.up_tan[3];
                if dir.1 < -0.01 {
                    let [ex, ey, ez, t] = f.eye_time;
                    let p = V(ex, ey, ez) - dir * (ey / dir.1);
                    if let Some(source) = self.water.tap(V(ex, ey, ez), p) {
                        self.ring = [p.0, p.2, t, 1.];
                        self.alarms.tap(source, t);
                    }
                }
            }
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shore_can_resume(state: *const State) -> bool {
    unsafe { &*state }.observation.back.is_some()
}

// The Cocoa run loop is synchronous on the main thread. The host copies
// geometry once, and the frame/pose bytes before returning to the run loop.
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_event(state: *mut State, action: u32, x: f32, y: f32) -> bool {
    let state = unsafe { &mut *state };
    if x.is_finite() && y.is_finite() {
        state.event(action, x, y);
    }
    state.walk.is_some()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_effect_enabled(state: *const State, action: u32) -> bool {
    let state = unsafe { &*state };
    match action {
        26 => !state.grain_off,
        27 => !state.spill_off,
        28 => !state.adaptation_off,
        29 => !state.focus_drift_off,
        30 => !state.dof_off,
        _ => false,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_focus_mix(state: *const State) -> f32 {
    unsafe { &*state }.focus_mix()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_focus_distance(state: *const State) -> f32 {
    unsafe { &*state }.focus_distance
}

fn borrowed_data<T>(slice: &[T]) -> *const T {
    if slice.is_empty() {
        std::ptr::null()
    } else {
        slice.as_ptr()
    }
}

// SAFETY for these entry points: native/scene.h requires exclusive state
// and disjoint output storage. Only the imprint slice borrows from state.
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_tracks(
    state: *mut State,
    out: *mut abi::Tracks,
    capacity_bytes: usize,
) -> bool {
    let tracks = |s: &mut State| {
        let prints = s.alarms.imprints();
        Some(abi::Tracks {
            patches: std::array::from_fn(|i| {
                let p = life::crawler_center(i);
                [p.0, p.2, 0., 0.]
            }),
            imprints: borrowed_data(prints),
            imprint_count: prints.len(),
        })
    };
    unsafe { transfer::write(state, out, capacity_bytes, tracks) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shore_frame(
    state: *mut State,
    dt: f32,
    aspect: f32,
    out: *mut abi::ShoreDraw,
    capacity_bytes: usize,
) -> bool {
    if !dt.is_finite() || dt < 0. || !aspect.is_finite() || aspect <= 0. {
        return false;
    }
    let draw = |s: &mut State| {
        let frame = s.advance(dt, aspect);
        let wakes = s.history.sample(&s.alarms, &s.poses, frame.eye_time[3]);
        let mut plumes = [abi::Plume::default(); abi::SILT_CAPACITY];
        let plume_count = s.sediment.sample(&s.alarms, s.time as f32, &mut plumes);
        Some(abi::ShoreDraw {
            model: transfer::model(frame, &s.poses),
            waves: s.foot_waves(),
            wakes,
            shadows: s.poses.shadows(),
            plumes,
            plume_count,
        })
    };
    unsafe { transfer::write(state, out, capacity_bytes, draw) }
}
#[cfg_attr(target_os = "macos", link(name = "GameController", kind = "framework"))]
unsafe extern "C" {
    fn shore_run(
        state: *mut std::ffi::c_void,
        shader: *const c_char,
        vertices: *const Vertex,
        vertex_count: usize,
        indices: *const u32,
        ranges: *const abi::ShoreRanges,
        images: *const abi::ShoreImages,
        shore: *const [u8; 2],
        width: usize,
        height: usize,
        png: *const c_char,
        recorder: *mut std::ffi::c_void,
    ) -> i32;
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1).peekable();
    let mut state = State::default();
    let mut png = None;
    let mut recorder = capture::from_args(&mut args)?;
    let usage = "asase [--snapshot PATH] [--view 0..17] [--time SECONDS] \
                 [--no-grain] [--no-spill] [--no-adaptation] [--no-focus-drift] [--no-dof]";
    if let Some(r) = &recorder {
        state.start_view(r.tape.view);
        state.time = r.tape.time.unwrap();
        png = Some(r.directory.clone());
    }
    while let Some(s) = args.next() {
        match s.to_str() {
            Some("--no-grain") => state.grain_off = true,
            Some("--no-spill") => state.spill_off = true,
            Some("--no-adaptation") => state.adaptation_off = true,
            Some("--no-focus-drift") => state.focus_drift_off = true,
            Some("--no-dof") => state.dof_off = true,
            Some("--snapshot") => {
                png = Some(
                    CString::new(args.next().ok_or(usage)?.as_encoded_bytes())
                        .map_err(|_| usage)?,
                )
            }
            Some("--view") => {
                let index = args
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .filter(|&v| v <= 17)
                    .ok_or(usage)?;
                state.start_view(index);
            }
            Some("--time") => {
                state.time = args
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .filter(|v| (0.0..=86400.0).contains(v))
                    .ok_or(usage)?
            }
            Some(arg) if arg.starts_with("-psn_") => (),
            _ => return Err(usage.into()),
        }
    }
    let (scene, stones) = igarape::scene::shore()?;
    let m = scene.mesh;
    state.touch = life::Touch::new(stones);
    state.alarms = life::Alarms::on_bed(&state.touch);
    state.water = street::shoreline::build(&m, scene.ranges.animals_start);
    state.visibility = visibility::Visibility::build(&m);
    let shader = CString::new(SHADER).unwrap();
    let status = unsafe {
        shore_run(
            (&raw mut state).cast(),
            shader.as_ptr(),
            m.vertices.as_ptr(),
            m.vertices.len(),
            m.indices.as_ptr(),
            &scene.ranges,
            &IMAGES,
            state.water.pixels().as_ptr(),
            street::shoreline::WIDTH,
            street::shoreline::HEIGHT,
            png.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            capture::context(&mut recorder),
        )
    };
    if let Some(mut r) = recorder {
        r.finish().map_err(|e| e.to_string())?;
    }
    if status == 0 {
        Ok(())
    } else {
        Err("浅瀬を描画できませんでした".into())
    }
}
fn main() -> ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--report")) {
        return report::run();
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shore_transfer_checks_capacity_before_advancing_or_writing() {
        let mut s = State::default();
        transfer::rejects_invalid_output(|ptr, n| unsafe { shore_frame(&mut s, 0.1, 1.6, ptr, n) });
        transfer::rejects_invalid_output(|ptr, n| unsafe { shore_tracks(&mut s, ptr, n) });
        let mut out = std::mem::MaybeUninit::uninit();
        let bytes = size_of::<abi::ShoreDraw>();
        unsafe {
            assert!(!shore_frame(
                std::ptr::null_mut(),
                0.1,
                1.6,
                out.as_mut_ptr(),
                bytes
            ));
            assert!(!shore_frame(&mut s, 0.1, 0., out.as_mut_ptr(), bytes));
            assert!(!shore_frame(&mut s, f32::NAN, 1.6, out.as_mut_ptr(), bytes));
        }
        assert_eq!(s.time, 0.);
    }

    #[test]
    fn shore_transfer_owns_poses_across_tracks_and_later_frames() {
        let mut s = State {
            time: 16.,
            ..Default::default()
        };
        s.touch = life::Touch::new(street::drift(&mut Mesh::default()));
        s.alarms = life::Alarms::on_bed(&s.touch);
        let mut out = std::mem::MaybeUninit::uninit();
        let bytes = size_of::<abi::ShoreDraw>();
        assert!(unsafe { shore_frame(&mut s, 0., 1.6, out.as_mut_ptr(), bytes) });
        let draw = unsafe { out.assume_init() };
        let poses: Vec<_> = s.poses.palette().collect();
        assert!(draw.model.poses.as_slice() == poses);
        assert_eq!(draw.model.feet.tips, s.poses.feet.tips);
        assert_eq!(draw.model.plates.frames, s.poses.plates.frames);
        assert_eq!(draw.model.plates.probes, s.poses.plates.probes);
        assert_eq!(draw.shadows, s.poses.shadows());
        assert!(draw.plume_count <= draw.plumes.len());

        let mut tracks = std::mem::MaybeUninit::uninit();
        assert!(unsafe { shore_tracks(&mut s, tracks.as_mut_ptr(), size_of::<abi::Tracks>()) });
        let tracks = unsafe { tracks.assume_init() };
        assert!(tracks.imprint_count > 0 && !tracks.imprints.is_null());
        // As on the native side, finish reading the borrow before re-entry.
        let copy =
            unsafe { std::slice::from_raw_parts(tracks.imprints, tracks.imprint_count) }.to_vec();
        assert_eq!(copy, s.alarms.imprints());
        for (i, patch) in tracks.patches.iter().enumerate() {
            let p = life::crawler_center(i);
            assert_eq!(*patch, [p.0, p.2, 0., 0.]);
        }
        let mut next = std::mem::MaybeUninit::uninit();
        assert!(unsafe { shore_frame(&mut s, 0.1, 1.6, next.as_mut_ptr(), bytes) });
        assert!(!s.poses.palette().eq(poses.iter().copied()));
        assert!(draw.model.poses.as_slice() == poses);
        assert_eq!(draw.model.frame.eye_time[3], 16.);
    }

    #[test]
    fn observed_walk_and_escape_keep_their_interactions() {
        for (src, last) in [
            (include_str!("../../../scenes/shore/walk.scene"), 491),
            (include_str!("../../../scenes/shore/escape.scene"), 125),
            (include_str!("../../../scenes/shore/tracks.scene"), 89),
            (include_str!("../../../scenes/shore/entry.scene"), 67),
        ] {
            let tape = capture::Tape::parse(src).unwrap();
            let mut state = State::default();
            state.start_view(tape.view);
            state.time = tape.time.unwrap();
            state.touch = life::Touch::new(street::drift(&mut Mesh::default()));
            state.alarms = life::Alarms::on_bed(&state.touch);
            let mut wet = false;
            let mut escape = None;
            for i in 0..=last {
                tape.apply(i, &mut state, 16. / 9.);
                state.advance(if i == 0 { 0. } else { 1. / 60. }, 16. / 9.);
                let trace = state.trace();
                wet |= trace.waves.ring[0] > 0.;
                if trace.escaping & 1 != 0 {
                    escape.get_or_insert(i);
                }
                match (tape.view, i) {
                    (5, 385..=447) => assert_eq!(trace.subject, "swimmer-2"),
                    (5, _) => assert_eq!(trace.mode, "walk"),
                    (1, 22) => assert!(trace.tap.is_some()),
                    (13, 89) => {
                        assert_eq!(trace.subject, "crawler-7");
                        assert!(!trace.tracks.is_empty());
                    }
                    _ => {}
                }
            }
            if tape.view == 5 {
                assert!(wet)
            }
            if tape.view == 1 {
                assert_eq!(escape, Some(36))
            }
        }
    }

    #[test]
    fn grain_toggle_preserves_the_frozen_frame_and_survives_camera_changes() {
        let mut s = State::default();
        s.advance(1. / 30., 1.5);
        s.event(5, 0., 0.);
        let initial = s.advance(0., 1.5);
        assert!(initial.light[3] > 0.);
        s.event(26, 0., 0.);
        let mut off = s.advance(0.05, 1.5);
        assert_eq!(off.light[3], 0.);
        off.light[3] = initial.light[3];
        assert_eq!(off, initial);
        s.event(25, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light[3], 0.);
        s.event(26, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light[3], initial.light[3]);
    }

    #[test]
    fn sky_spill_is_independent_of_grain_and_solar_bloom() {
        let mut s = State::default();
        s.event(25, 0., 0.);
        s.event(5, 0., 0.);
        let original = s.advance(0., 1.5);
        assert!(original.focus[2] > 0. && original.light_right[1] > 0.);
        s.event(27, 0., 0.);
        let mut off = s.advance(0.05, 1.5);
        assert_eq!(off.light_right[1], 0.);
        off.light_right[1] = original.light_right[1];
        assert_eq!(off, original);
        s.event(26, 0., 0.);
        s.event(1, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light_right[1], 0.);
        s.event(27, 0., 0.);
        let on = s.advance(0., 1.5);
        assert!(on.light_right[1] > 0.);
        assert_eq!(on.light[3], 0.);
    }

    #[test]
    fn adaptation_toggle_leaves_the_scene_clock_and_other_effects_alone() {
        let mut s = State::default();
        let enabled = |s: &State, id| unsafe { shore_effect_enabled(s, id) };
        assert!(enabled(&s, 28));
        s.event(5, 0., 0.);
        let original = s.advance(0., 1.5);
        s.event(28, 0., 0.);
        assert_eq!(original, s.advance(0.05, 1.5));
        s.event(25, 0., 0.);
        assert!(!enabled(&s, 28));
        assert!(enabled(&s, 26) && enabled(&s, 27));
        s.event(27, 0., 0.);
        s.event(28, 0., 0.);
        assert!(enabled(&s, 28) && !enabled(&s, 27));
    }

    #[test]
    fn lens_tracks_apparent_depth_and_switches_to_metering_for_walks() {
        let mut s = State::default();
        let enabled = |s: &State| unsafe { shore_effect_enabled(s, 30) };
        assert!(enabled(&s));
        for preset in [1, 2] {
            s.event(preset, 0., 0.);
            let mut max_offset = 0_f32;
            for _ in 0..90 {
                let frame = s.advance(1. / 30., 1.5);
                let [x, y, z, _] = frame.eye_time;
                let [u, v, w, _] = frame.forward;
                let [a, b, c, _] = s.poses.animals[s.camera.follow.unwrap()].center;
                let mu = (V(x, y, z) - V(a, b, c)).unit().1;
                let apparent = V(a, b * mu / (0.7778 + mu * mu).sqrt(), c);
                let offset = apparent - V(x, y, z) - V(u, v, w) * s.focus_distance;
                // The plane passes through the swimmer even when its image
                // no longer coincides with the optical axis.
                assert!(offset.dot(V(u, v, w)).abs() < 1e-5);
                max_offset = max_offset.max(offset.len());
            }
            if preset == 1 {
                assert!(max_offset > 0.02 && max_offset < 0.10);
            } else {
                assert!(max_offset < 1e-5);
            }
        }
        s.event(5, 0., 0.);
        let original = s.advance(0., 1.5);
        let drift = s.focus_mix();
        s.event(30, 0., 0.);
        assert!(!enabled(&s));
        assert_eq!(original, s.advance(0.05, 1.5));
        assert_eq!(drift, s.focus_mix());
        s.event(13, 0., 0.);
        s.advance(0., 1.5);
        assert_eq!(s.focus_distance, 0.);
        assert!(!enabled(&s));
        s.event(30, 0., 0.);
        assert!(enabled(&s));
        s.event(13, 0., 0.);
        s.advance(0., 1.5);
        assert!(s.focus_distance > 0.);
    }

    #[test]
    fn focus_drift_is_bounded_and_cannot_move_the_camera() {
        let mut s = State::default();
        let mut range = (1.0_f32, 0.0_f32);
        for frame in 0..3600 {
            s.time = frame as f64 / 60.;
            let mix = s.focus_mix();
            assert!((0.0..=1.0).contains(&mix));
            range = (range.0.min(mix), range.1.max(mix));
        }
        assert!(range.0 < 0.001 && range.1 > 0.95);
        s.time = 5.;
        assert!((s.focus_mix() - 0.626).abs() < 0.001);
        s.event(25, 0., 0.);
        s.event(5, 0., 0.);
        let original = s.advance(0., 1.5);
        let mix = s.focus_mix();
        s.event(29, 0., 0.);
        assert_eq!(s.focus_mix(), 0.);
        assert_eq!(s.advance(0.05, 1.5), original);
        s.event(29, 0., 0.);
        assert_eq!(s.focus_mix(), mix);
        assert_eq!(s.advance(0.05, 1.5), original);
    }

    #[test]
    fn bloom_follows_the_sun_across_the_view_edge() {
        let mut s = State::default();
        s.event(1, 0., 0.);
        assert_eq!(s.advance(0., 1.5).focus[2], 0.);
        s.event(25, 0., 0.);
        assert!(s.advance(0., 1.5).focus[2] > 0.);
        // Tilt down until the sun itself is just above the top edge.
        s.event(8, 0., 215.);
        let edge = s.advance(0., 1.5);
        let vec = |v: [f32; 4]| V(v[0], v[1], v[2]);
        let sun = vec(edge.light);
        assert!(sun.dot(vec(edge.up_tan)) > edge.up_tan[3] * sun.dot(vec(edge.forward)));
        assert!(edge.focus[2] > 0.);
        s.event(8, 0., 260.);
        assert_eq!(s.advance(0., 1.5).focus[2], 0.);
    }

    #[test]
    fn walking_keeps_shadow_scale_stable_while_the_eye_bobs() {
        let mut s = State::default();
        s.event(13, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(11, 4., 0.);
        let mut height_change = 0.0_f32;
        for _ in 0..90 {
            let frame = s.advance(1. / 60., 1.5);
            height_change = height_change.max((frame.eye_time[1] - start.eye_time[1]).abs());
            assert_eq!(frame.light_right[3], start.light_right[3]);
        }
        assert!(height_change > 0.005);
    }

    #[test]
    fn pole_shortcut_returns_to_the_closeup_after_walking() {
        let mut s = State::default();
        s.event(20, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(11, 8., 0.);
        s.event(8, 90., 10.);
        s.advance(0.1, 1.5);
        s.event(20, 0., 0.);
        let end = s.advance(0., 1.5);
        assert_eq!(start.forward, end.forward);
        assert_eq!(start.eye_time[..3], end.eye_time[..3]);
        assert_eq!(s.keys, 0);
    }

    #[test]
    fn pad_drift_does_not_release_tracking_or_change_the_lens() {
        let mut s = State::default();
        s.event(1, 0., 0.);
        s.event(5, 0., 0.);
        let before = s.advance(0., 1.5);
        s.event(16, 0.08, -0.1);
        s.event(17, 0.09, 0.1);
        s.event(18, 0.02, 0.);
        assert_eq!(before, s.advance(0.1, 1.5));
        assert_eq!(s.camera.follow, Some(0));
        s.event(16, 0.4, 0.);
        s.advance(0.1, 1.5);
        assert!(s.camera.follow.is_none());
    }

    #[test]
    fn pad_walking_scales_with_stick_and_never_exceeds_keyboard_pace() {
        let travel = |x, y| {
            let mut s = State::default();
            s.event(13, 0., 0.);
            s.event(16, x, y);
            let origin = s.advance(0., 1.5).eye_time;
            let mut end = origin;
            for _ in 0..60 {
                end = s.advance(1. / 60., 1.5).eye_time;
            }
            (end[0] - origin[0]).hypot(end[2] - origin[2])
        };
        let full = travel(0., 1.);
        assert!((1.15..1.23).contains(&full));
        assert!((travel(1., 1.) - full).abs() < 0.03);
        assert!((0.38..0.44).contains(&(travel(0., 0.5) / full)));
    }

    #[test]
    fn pad_look_and_zoom_follow_elapsed_time_and_clear_on_focus_loss() {
        let mut s = State::default();
        s.event(13, 0., 0.);
        s.event(5, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(17, 0.7, 0.7);
        s.event(18, 0., 1.);
        assert_eq!(start, s.advance(0., 1.5));
        let moved = s.advance(0.1, 1.5);
        assert!(moved.forward[0] > start.forward[0]);
        assert!(moved.forward[1] > start.forward[1]);
        assert!(moved.up_tan[3] < start.up_tan[3]);
        s.event(16, 0., 1.);
        s.event(15, 0., 0.);
        assert_eq!(moved, s.advance(0.1, 1.5));
        s.event(18, 1., 0.);
        assert!(s.advance(0.1, 1.5).up_tan[3] > moved.up_tan[3]);
    }

    #[test]
    fn orbit_stays_inside_kerbs_and_above_water() {
        let mut s = State::default();
        for i in 0..5 {
            s.event(i, 0., 0.);
            for _ in 0..40 {
                s.event(8, 60., -30.);
                let f = s.advance(0.1, 1.6);
                assert!(f.eye_time[0].abs() < 4.3 && f.eye_time[1] > 0.01);
            }
        }
    }
    #[test]
    fn freeze_keeps_camera_live() {
        let mut s = State::default();
        s.event(5, 0., 0.);
        let first = s.advance(0., 1.5);
        assert_eq!(first, s.advance(0.1, 1.5));
        s.event(9, -0.5, 0.);
        assert_ne!(first, s.advance(0.1, 1.5));
    }

    #[test]
    fn tracking_wraps_within_species_and_walking_releases_it() {
        let mut s = State::default();
        for (key, start, end) in [(1, 0, life::SWIMMERS), (2, life::SWIMMERS, life::COUNT)] {
            s.event(key, 0., 0.);
            s.event(6, 0., 0.);
            assert_eq!(s.camera.follow, Some(end - 1));
            s.event(7, 0., 0.);
            assert_eq!(s.camera.follow, Some(start));
            let frame = s.advance(0.1, 1.6);
            assert_eq!(frame.light_right[0], s.poses.animals[start].center[0]);
            s.event(11, 8., 0.);
            s.advance(0.1, 1.6);
            assert!(s.camera.follow.is_none());
            s.event(11, 0., 0.);
        }
    }

    #[test]
    fn tapping_while_paused_waits_for_the_water_to_move() {
        let mut s = State {
            time: 17.65,
            ..State::default()
        };
        s.event(1, 0., 0.);
        s.event(5, 0., 0.);
        s.advance(0., 1.);
        let here = s.poses.animals[0].center;
        s.event(12, 0., 0.);
        s.advance(2., 1.);
        assert_eq!(s.poses.animals[0].center, here);
        s.event(5, 0., 0.);
        for _ in 0..120 {
            s.advance(1. / 60., 1.);
        }
        assert!(s.poses.animals[0].center[0] - here[0] > 0.08);
        let [x, _, z, _] = s.poses.animals[0].center;
        assert!((x - s.camera.target.0).hypot(z - s.camera.target.2) < 0.10);
    }

    #[test]
    fn kerb_taps_are_silent_and_the_washout_remains_open() {
        let (scene, stones) = igarape::scene::shore().unwrap();
        let water = street::shoreline::build(&scene.mesh, scene.ranges.animals_start);
        // The middle tap would land on *open* water behind the block.
        let behind = V(4.550892, 0., -6.144435);
        assert!(water.contact(behind).is_some());
        let kerb = V(4.425, 0., -6.115);
        assert!(street::flooded(kerb.0, kerb.2));
        assert!(water.contact(kerb).is_none());

        // The same submerged chip still supports the trilobite's feet.
        let chip = V(-3.126, 0., 0.662);
        let top = stones.top(chip).unwrap();
        assert!(street::height(chip.0, chip.2) < top && top < 0.);
        assert!(water.tap(chip + V::UP, chip).is_some());
        let grit = V(3.145, 0., -8.665);
        assert!(street::flooded(grit.0, grit.2) && stones.top(grit).unwrap() > 0.);
        assert!(water.contact(grit).is_none());
        let shallow = V(-0.165, 0., -9.525);
        assert!((-0.002..0.).contains(&street::height(shallow.0, shallow.2)));
        assert!(water.tap(shallow + V::UP, shallow).is_some());

        let tape =
            capture::Tape::parse(include_str!("../../../scenes/shore-input/kerb.scene")).unwrap();
        let mut s = State {
            water,
            time: tape.time.unwrap(),
            ..State::default()
        };
        s.start_view(tape.view);
        for i in 0..=35 {
            tape.apply(i, &mut s, 16. / 9.);
            s.advance(if i == 0 { 0. } else { 1. / 60. }, 16. / 9.);
            if i < 35 {
                assert_eq!(s.ring, [0.; 4]);
            }
        }
        let [x, z, _, active] = s.ring;
        assert!(active == 1. && (x - 4.455).hypot(z + 5.055) < 0.0001);
        let prior = s.ring;
        s.event(12, -0.5906173, 0.2530237);
        assert_eq!(prior, s.ring);
    }

    #[test]
    fn only_submerged_pavement_takes_a_ripple() {
        let mut s = State::default();
        s.advance(0.1, 1.6);
        s.event(12, 0., 0.);
        let [x, z, _, active] = s.ring;
        assert_eq!(active, 1.);
        assert!(street::height(x, z) < 0.);
        s.camera.target = V(0., 0., 9.99);
        s.advance(0.1, 1.6);
        s.event(12, 0., 0.);
        assert_eq!(s.ring[2], 0.1);
    }

    #[test]
    fn leaving_walk_restores_view_and_releases_input() {
        let mut s = State::default();
        s.event(1, 0., 0.);
        s.event(5, 0., 0.);
        let before = s.advance(0., 1.6);
        s.event(13, 0., 0.);
        s.event(8, 100., 50.);
        s.event(11, 8., 0.);
        assert_ne!(before, s.advance(0.1, 1.6));
        s.event(15, 0., 0.);
        let stopped = s.advance(0., 1.6);
        assert_eq!(s.keys, 0);
        assert_eq!(stopped.eye_time[2], s.advance(0.1, 1.6).eye_time[2]);
        s.event(13, 0., 0.);
        assert_eq!(before, s.advance(0., 1.6));
        s.event(13, 0., 0.);
        s.event(3, 0., 0.);
        assert!(s.walk.is_none() && s.camera.follow.is_none());
    }
}
