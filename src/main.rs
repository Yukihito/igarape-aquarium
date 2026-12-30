use igarape::{abi, math, mesh, tracking};
mod aquarium;
mod benchmark;
mod camera;
mod exterior;
mod fish;
mod food;
mod habitat;
mod observation;
mod population;
mod shrimp;
mod waves;

use abi::{Draw, Frame, Scene, Selection};
use aquarium::Aquarium;
use camera::{Follow, Scenery, Subject};
use fish::Species;
use math::V;
use mesh::{Mesh, Pose};
use observation::{Action, Session};
use std::ffi::{CString, c_char, c_int};
use std::path::PathBuf;
use std::process::ExitCode;

include!(concat!(env!("OUT_DIR"), "/layout.rs"));

fn vec4(v: V, w: f32) -> [f32; 4] {
    [v.0, v.1, v.2, w]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Tank,
    Shrimp,
    Fish(Species),
}

const DAYLIGHT: V = V(-0.145, 0.96, 0.24);
const TANK_OVERVIEW: f32 = 12.05;
const MAX_CLOSEUP_DISTANCE: f32 = 4.2;
const FISH_PORTRAIT: f32 = 2.65;
const SHRIMP_PORTRAIT: f32 = 1.86;
const HALF_FOV_TAN: f32 = 0.294;
// Three arrow steps below the feeding view, without consuming any manual pan.
const OVERVIEW_HEIGHT: f32 = 2.21 - 0.045 * (2. * TANK_OVERVIEW * HALF_FOV_TAN);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lighting {
    White,
    Evening,
}

impl Lighting {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "white" => Some(Self::White),
            "evening" => Some(Self::Evening),
            _ => None,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::White => Self::Evening,
            Self::Evening => Self::White,
        }
    }
}

const PLANT_COUNT: u32 = 6;

struct State {
    plant: u32,
    lighting: Lighting,
    aquarium: Aquarium,
    poses: Vec<Pose>,
    view: View,
    exterior: Option<exterior::Exterior>,
    individuals: [usize; Species::ALL.len()],
    shrimp_index: usize,
    follow: Option<Follow>,
    scenery: Scenery,
    bounce: habitat::BounceLight,
    legs: shrimp::LegRig,
    shrimp_tracks: [V; shrimp::COUNT],
    time: f64,
    yaw: f32,
    elevation: f32,
    distance: f32,
    pan: [f32; 2],
}
impl State {
    fn new(aquarium: Aquarium, poses: Vec<Pose>, mesh: &Mesh) -> Self {
        let mut state = State {
            plant: 0,
            lighting: Lighting::White,
            aquarium,
            poses,
            view: View::Tank,
            exterior: None,
            individuals: [0; Species::ALL.len()],
            shrimp_index: 0,
            follow: None,
            scenery: Scenery::new(mesh),
            bounce: habitat::BounceLight::new(mesh),
            time: 0.,
            yaw: 0.,
            elevation: 0.,
            distance: 0.,
            pan: [0.; 2],
            legs: [abi::ShrimpRig::default(); shrimp::COUNT],
            shrimp_tracks: [V::default(); shrimp::COUNT],
        };
        state.reset();
        state.sample(0.);
        state
    }

    fn reset(&mut self) {
        self.plant = 0;
        self.follow = None;
        self.exterior = None;
        self.view = View::Tank;
        self.yaw = 0.;
        self.elevation = 0.;
        self.distance = TANK_OVERVIEW;
        self.pan = [0.; 2];
    }

    fn pan(&mut self, x: f32, y: f32) {
        if let Some(camera) = &mut self.exterior {
            return camera.pan(x, y);
        }
        if self.view != View::Tank {
            return;
        }
        // Both input axes are fractions of the viewport height. At the
        // focus plane a grabbed point follows the cursor at every zoom.
        let height = 2. * self.distance * HALF_FOV_TAN;
        self.pan[0] = (self.pan[0] + x * height).clamp(-3.8, 3.8);
        self.pan[1] = (self.pan[1] + y * height).clamp(-1.6, 1.8);
    }
    fn focus_shrimp(&mut self) {
        self.exterior = None;
        self.view = View::Shrimp;
        self.yaw = 0.;
        self.elevation = 0.26;
        self.distance = SHRIMP_PORTRAIT;
        self.acquire_subject();
    }
    fn acquire_subject(&mut self) {
        let subject = self.subject().expect("animal view");
        let mut follow = Follow::new(self.time, &subject);
        follow.acquire(&subject, self.yaw, self.elevation, &self.scenery);
        self.follow = Some(follow);
    }
    fn focus_fish(&mut self, kind: Species) {
        self.exterior = None;
        if !matches!(self.view, View::Fish(_)) {
            self.yaw = 0.26;
            self.elevation = 0.11;
            self.distance = FISH_PORTRAIT;
        }
        self.view = View::Fish(kind);
        self.acquire_subject();
    }

    fn step_individual(&mut self, next: bool) {
        let step = |number: &mut usize, count: usize| {
            *number = (*number + if next { 1 } else { count - 1 }) % count;
        };
        match self.view {
            View::Tank => (),
            View::Fish(kind) => {
                step(
                    &mut self.individuals[kind as usize],
                    self.aquarium.group(kind).len(),
                );
                self.acquire_subject();
            }
            View::Shrimp => {
                step(&mut self.shrimp_index, shrimp::COUNT);
                self.acquire_subject();
            }
        }
    }

    fn selection(&self) -> Selection {
        if self.exterior.is_some() {
            return Selection::default();
        }
        match self.view {
            View::Tank => Selection::default(),
            View::Shrimp => Selection {
                fish_key: 0,
                number: self.shrimp_index as u32 + 1,
                count: shrimp::COUNT as u32,
            },
            View::Fish(kind) => Selection {
                fish_key: kind as u32 + 1,
                number: self.individuals[kind as usize] as u32 + 1,
                count: self.aquarium.group(kind).len() as u32,
            },
        }
    }

    fn sample(&mut self, time: f64) {
        self.time = time;
        let first = self.poses.len() - shrimp::COUNT - food::SLOTS;
        let (fish, floor) = self.poses.split_at_mut(first);
        self.aquarium.update(time, fish);
        for kind in [Species::Cardinal, Species::Rummy] {
            for pose in &mut fish[self.aquarium.group(kind)] {
                let [x, y, z, _] = pose.center;
                pose.pelvic = self.bounce.sample(V(x, y, z));
            }
        }
        let (shrimp, grains) = floor.split_at_mut(shrimp::COUNT);
        (self.legs, self.shrimp_tracks) = self.aquarium.sample_floor(time, fish, shrimp, grains);
    }

    fn subject(&self) -> Option<Subject> {
        let (fish, shrimp) = self
            .poses
            .split_at(self.poses.len() - shrimp::COUNT - food::SLOTS);
        match self.view {
            View::Tank => None,
            View::Shrimp => {
                let pose = shrimp[self.shrimp_index];
                let track = self.shrimp_tracks[self.shrimp_index];
                let heading = pose.attitude[0];
                let scale = pose.center[3];
                // Ease the closest part of the zoom toward the ventral food basin.
                let close = ((0.74 - self.distance) / 0.30).clamp(0., 1.);
                let close = close * close * (3. - 2. * close);
                let reach = 0.15 + 0.13 * close;
                let target = track
                    + V(
                        reach * heading.cos(),
                        -0.033 - 0.036 * close,
                        reach * heading.sin(),
                    ) * scale;
                let front = V(heading.cos(), 0., heading.sin());
                Some(Subject {
                    look: target,
                    pecking: false,
                    mouth: track + (front * 0.32 - V::UP * 0.06) * scale,
                    eye: track + (front * 0.28 + V::UP * 0.05) * scale,
                    heading: 0.54 * heading.cos(),
                    follow_heading: true,
                    distance: self.distance,
                    focus_margin: 0.32 * scale,
                })
            }
            View::Fish(kind) => {
                let id = self.aquarium.group(kind).start + self.individuals[kind as usize];
                let pose = fish[id];
                let [x, y, z, scale] = pose.center;
                let [heading, pitch, ..] = pose.attitude;
                let forward = V(
                    heading.cos() * pitch.cos(),
                    pitch.sin(),
                    heading.sin() * pitch.cos(),
                );
                // At portrait distance follow the body, so a stationary
                // turn cannot swing the background. Dolly in toward the cheek.
                let close =
                    ((FISH_PORTRAIT - self.distance) / (FISH_PORTRAIT - 1.45)).clamp(0., 1.);
                let close = close * close * (3. - 2. * close);
                let cheek_offset = (forward * 0.22 + V::UP * 0.025) * scale;
                // Allow for the tall dorsal and anal fins at the same
                // zoom setting, converging to the same facial magnification.
                let framing = if kind == Species::Angel {
                    1. + 0.26 * (1. - close)
                } else {
                    1.
                };
                let (eye, mouth) = kind.face_targets(pose);
                Some(Subject {
                    look: V(x, y, z) + cheek_offset * close,
                    pecking: self
                        .aquarium
                        .food()
                        .pecks
                        .iter()
                        .any(|p| p.kind == kind && p.fish == self.individuals[kind as usize]),
                    mouth,
                    eye,
                    heading: -heading,
                    follow_heading: false,
                    distance: self.distance * scale * framing,
                    focus_margin: 0.40 * scale,
                })
            }
        }
    }

    // Only the fixed camera clock commits filter history. A draw between ticks
    // evaluates the remainder without feeding it into the next frame.
    fn tracking(&self, subject: &Subject) -> Follow {
        self.follow
            .expect("acquired subject")
            .sample(self.time, subject)
    }

    fn advance_to(&mut self, time: f64) {
        debug_assert!(time >= self.time);
        if let Some(mut follow) = self.follow {
            const HZ: f64 = 32.;
            for tick in (follow.time * HZ) as u64 + 1..=(time * HZ) as u64 {
                self.sample(tick as f64 / HZ);
                let subject = self.subject().expect("sampling preserves selection");
                follow.advance(self.time, &subject, self.yaw, self.elevation, &self.scenery);
            }
            self.follow = Some(follow);
        }
        if self.time != time {
            self.sample(time);
        }
    }

    // Maximum background blur radius as a fraction of the image height.
    // Keep separation at portrait distance and fade toward the wide end.
    fn aperture(&self) -> f32 {
        let portrait = match self.view {
            View::Tank => return 0.,
            View::Fish(_) => FISH_PORTRAIT,
            View::Shrimp => SHRIMP_PORTRAIT,
        };
        let wide = ((self.distance - portrait) / (MAX_CLOSEUP_DISTANCE - portrait)).clamp(0., 1.);
        let close = (1. - self.distance / portrait).max(0.);
        (0.016 + 0.004 * close) * (1. - wide * wide * (3. - 2. * wide))
    }

    fn frame(&self, aspect: f32) -> Frame {
        let t = self.time as f32;
        let subject = self.subject();
        let (look, yaw, elevation, distance) = if let Some(camera) = &self.exterior {
            camera.look(aspect)
        } else if let Some(subject) = &subject {
            let follow = self.tracking(subject);
            (
                follow.look(subject),
                follow.yaw(self.yaw),
                follow.elevation(self.elevation),
                subject.distance,
            )
        } else {
            // Blend only the wide end of the zoom into the lower overview.
            const MIDWATER: f32 = 8.65;
            let wide = (self.distance - MIDWATER).max(0.) / (TANK_OVERVIEW - MIDWATER);
            let look = V(0., 1.80 + (OVERVIEW_HEIGHT - 1.80) * wide, -0.18);
            (look, self.yaw, self.elevation, self.distance)
        };
        let (s, c) = yaw.sin_cos();
        let (e, k) = elevation.sin_cos();
        let back = V(s * k, e, c * k);
        let right = V(c, 0., -s);
        let up = back.cross(right);
        let mut eye = look + back * distance;
        if self.exterior.is_none() && self.view == View::Tank {
            eye = eye + right * self.pan[0] + up * self.pan[1];
        }
        // Keep the shadow camera, caustics and shafts on the same axis.
        let light = match self.lighting {
            Lighting::White => DAYLIGHT,
            Lighting::Evening => V(-0.42, 0.89, 0.29),
        }
        .unit();
        let lr = V::UP.cross(light).unit();
        // The focus band follows the same individual as the camera. Its far
        // edge includes the fish's gill cover or the shrimp's feeding brushes.
        let focus = if self.exterior.is_some() {
            [distance, 0., 0., 0.]
        } else if let Some(s) = subject {
            let depth = (eye - s.look).dot(back);
            let aperture = self.aperture();
            // Reserve room for the snout when the fish turns toward the
            // camera. Follow actual subject depth even while the camera lags.
            let front = (depth - s.focus_margin).max(0.07);
            [depth + s.focus_margin, aperture, front, aperture]
        } else {
            // A deeper field for the tank. Leave the middle shoal and
            // distant planting sharp even when panning across the glass.
            [distance, 0., distance - 1.80, 0.0048]
        };
        Frame {
            focus,
            eye_time: vec4(eye, t),
            right_aspect: vec4(right, aspect),
            up_tan: vec4(
                up,
                self.exterior
                    .as_ref()
                    .map_or(HALF_FOV_TAN, |c| c.tan(aspect)),
            ),
            forward: vec4(-back, self.plant as f32),
            light: vec4(light, f32::from(self.lighting == Lighting::White)),
            // Skip the air in front of the tank when sampling the shaft volume.
            light_right: vec4(
                lr,
                if self.exterior.is_some() {
                    distance - 14.
                } else {
                    0.
                },
            ),
            light_up: vec4(light.cross(lr), 0.),
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_frame(
    state: *mut Session,
    dt: f64,
    aspect: f32,
    out: *mut Draw,
    capacity: usize,
) -> bool {
    // The main thread supplies an exclusive live Session and a separate
    // writable output allocation. Reject stale layouts before advancing.
    if state.is_null()
        || !state.is_aligned()
        || out.is_null()
        || !out.is_aligned()
        || capacity != size_of::<Draw>()
    {
        return false;
    }
    let session = unsafe { &mut *state };
    session.advance(dt);
    let s = &session.state;
    // Both slices stay live until the next mutable callback. Metal copies
    // their bytes while encoding the current frame.
    let draw = Draw {
        frame: s.frame(aspect),
        waves: waves::sample(s.time, s.aquarium.food().splashes(s.time)),
        poses: s.poses.as_ptr(),
        pose_bytes: std::mem::size_of_val(s.poses.as_slice()),
        rigs: s.legs.as_ptr(),
        rig_bytes: std::mem::size_of_val(&s.legs),
    };
    unsafe {
        out.write(draw);
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_camera(state: *mut Session, dx: f32, dy: f32, zoom: f32, reset: bool) {
    unsafe {
        (*state).input(if reset {
            Action::Reset
        } else {
            Action::Camera(dx, dy, zoom)
        });
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_outside(state: *const Session) -> bool {
    unsafe { (*state).state.exterior.is_some() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_toggle_outside(state: *mut Session) {
    unsafe { (*state).input(Action::Outside) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_pan(state: *mut Session, x: f32, y: f32) {
    unsafe { (*state).input(Action::Pan(x, y)) };
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_food_count(state: *const Session) -> u32 {
    unsafe { (*state).state.aquarium.food().visible_count() as u32 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_feed(state: *mut Session) -> u32 {
    unsafe { (*state).input(Action::Feed) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_feed_shrimp(state: *mut Session) -> bool {
    unsafe { (*state).input(Action::Wafer) != 0 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_focus_shrimp(state: *mut Session) {
    unsafe {
        (*state).input(Action::Shrimp(None));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_focus_fish(state: *mut Session, key: u32) {
    if let Some(kind) = Species::from_key(key) {
        unsafe {
            (*state).input(Action::Fish(kind, None));
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_step_individual(state: *mut Session, next: bool) {
    unsafe {
        (*state).input(Action::Step(next));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_selection(state: *const Session) -> Selection {
    unsafe { (*state).state.selection() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_recording(state: *const Session) -> bool {
    unsafe { (*state).is_recording() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_finish_recording(state: *mut Session) {
    if let Err(err) = unsafe { (*state).finish_recording() } {
        eprintln!("観察記録を保存できません: {err}");
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_mark(state: *mut Session) -> bool {
    unsafe { (*state).mark() }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_white_light(state: *const Session) -> bool {
    unsafe { (*state).state.lighting == Lighting::White }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_toggle_lighting(state: *mut Session) {
    unsafe {
        (*state).input(Action::ToggleLighting);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_plant(state: *const Session) -> u32 {
    unsafe { (*state).state.plant }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_show_plant(state: *mut Session, key: u32) {
    if key <= PLANT_COUNT {
        unsafe { (*state).input(Action::Plant(key)) };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_ssao(state: *const Session) -> bool {
    unsafe { (*state).ssao }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_toggle_ssao(state: *mut Session) {
    unsafe {
        (*state).input(Action::Toggle);
    }
}
unsafe extern "C" {
    fn aquarium_run(
        scene: *const Scene,
        snapshot: *const c_char,
        smoke: bool,
        samples: u32,
        lightweight: bool,
        benchmark: *mut abi::Benchmark,
    ) -> c_int;
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Igarapé: {error}");
            ExitCode::FAILURE
        }
    }
}
fn validate_mesh(mesh: &Mesh, poses: &[Pose]) -> std::io::Result<()> {
    let invalid = |message| std::io::Error::new(std::io::ErrorKind::InvalidData, message);
    let first = poses
        .len()
        .checked_sub(shrimp::COUNT + food::SLOTS)
        .ok_or_else(|| invalid("姿勢データが不足しています"))?;
    if mesh
        .indices
        .iter()
        .any(|&i| i as usize >= mesh.vertices.len())
    {
        return Err(invalid("メッシュの頂点番号が範囲外です"));
    }
    for v in &mesh.vertices {
        if !(-1.0..poses.len() as f32).contains(&v.animal)
            || v.animal.fract() != 0.
            || !shrimp::valid_indices(v, first)
        {
            return Err(invalid("頂点が参照する個体・関節番号が不正です"));
        }
    }
    Ok(())
}

fn run() -> std::io::Result<ExitCode> {
    let (mut replay, mut record, mut trace) = (None, None, None);
    let mut args = std::env::args_os().skip(1);
    let argc = args.len();
    let mut benchmark = None;
    let mut samples = 0;
    let mut lightweight = false;
    let mut snapshot = None;
    let mut time = 0.;
    let mut smoke = false;
    let mut ssao = true;
    let mut lighting = None;
    let mut initial_view = View::Tank;
    let mut outside = false;
    let mut habitat_probes = false;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(flag @ ("--replay" | "--record" | "--trace")) => {
                let Some(path) = args.next() else {
                    return usage();
                };
                let slot = match flag {
                    "--replay" => &mut replay,
                    "--record" => &mut record,
                    _ => &mut trace,
                };
                if slot.replace(PathBuf::from(path)).is_some() {
                    return usage();
                }
            }
            Some("--compare-benchmarks") if argc == 3 => {
                let (Some(before), Some(after)) = (args.next(), args.next()) else {
                    return usage();
                };
                benchmark::compare(&PathBuf::from(before), &PathBuf::from(after))?;
                return Ok(ExitCode::SUCCESS);
            }
            Some(mode @ ("--benchmark" | "--benchmark-lightweight")) if argc == 2 => {
                // This mode owns the time, camera, sample count and SSAO.
                let Some(dir) = args.next() else {
                    return usage();
                };
                benchmark = Some((PathBuf::from(dir), mode == "--benchmark-lightweight"));
            }
            Some("--habitat-probes") => habitat_probes = true,
            Some("--lightweight") if samples == 0 => lightweight = true,
            Some("--msaa") if !lightweight => {
                samples = match args.next().as_deref().and_then(|s| s.to_str()) {
                    Some("1") => 1,
                    Some("4") => 4,
                    _ => return usage(),
                }
            }
            Some("--snapshot") => {
                let Some(path) = args.next() else {
                    return usage();
                };
                use std::os::unix::ffi::OsStrExt;
                snapshot = Some(CString::new(path.as_bytes()).unwrap());
            }
            Some("--time") => {
                let Some(t) = args
                    .next()
                    .and_then(|s| s.to_str()?.parse::<f64>().ok())
                    .filter(|t| t.is_finite() && (0.0..=86400.).contains(t))
                else {
                    return usage();
                };
                time = t;
            }
            Some("--outside") => outside = true,
            Some("--shrimp-view") => initial_view = View::Shrimp,
            Some("--fish-view") => {
                let Some(kind) = args
                    .next()
                    .and_then(|s| s.to_str()?.parse().ok())
                    .and_then(Species::from_key)
                else {
                    return usage();
                };
                initial_view = View::Fish(kind);
            }
            Some("--lighting") => {
                let Some(mode) = args
                    .next()
                    .as_deref()
                    .and_then(|s| Lighting::parse(s.to_str()?))
                else {
                    return usage();
                };
                lighting = Some(mode);
            }
            Some("--ssao") => ssao = true,
            Some("--no-ssao") => ssao = false,
            Some("--smoke-test") => smoke = true,
            Some(s) if s.starts_with("-psn_") => {}
            _ => return usage(),
        }
    }
    if replay.is_some() && (record.is_some() || initial_view != View::Tank || outside)
        || outside && initial_view != View::Tank
        || trace.is_some() && replay.is_none()
        || record.is_some() && snapshot.is_some()
    {
        return usage();
    }
    if let Some(path) = &snapshot {
        use std::os::unix::ffi::OsStrExt;
        let output = std::path::Path::new(std::ffi::OsStr::from_bytes(path.as_bytes()));
        if [replay.as_ref(), trace.as_ref()]
            .into_iter()
            .flatten()
            .any(|p| {
                p == output || (p.exists() && p.canonicalize().ok() == output.canonicalize().ok())
            })
        {
            return usage();
        }
    }
    let mut mesh = Mesh::default();
    let mut aquarium = Aquarium::with_habitat(&mut mesh);
    let mut poses = aquarium.poses(0.);
    shrimp::build(&mut mesh, poses.len());
    food::build(&mut mesh, poses.len() + shrimp::COUNT);
    let shell_start = mesh.indices.len();
    shrimp::build_shells(&mut mesh, poses.len());
    let translucent_start = mesh.indices.len();
    let tetra_tail_end = aquarium.build_translucent_fins(&mut mesh);
    shrimp::build_appendages(&mut mesh, poses.len());
    shrimp::build_pleopods(&mut mesh, poses.len());
    poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
    let mut state = State::new(aquarium, poses, &mesh);
    if let Some(mode) = lighting {
        state.lighting = mode;
    }
    let mut session = Session::new(state, ssao);
    if let Some(path) = replay {
        session.load(&path)?;
        if let Some(file) = trace {
            session.trace(&file, time)?;
            if snapshot.is_none() {
                return Ok(ExitCode::SUCCESS);
            }
        } else {
            session.seek(time);
        }
    } else {
        session.seek(time);
        if let Some(path) = record {
            session.record(&path)?;
        }
        if outside {
            session.input(Action::Outside);
        }
        match initial_view {
            View::Tank => (),
            View::Shrimp => {
                session.input(Action::Shrimp(None));
            }
            View::Fish(k) => {
                session.input(Action::Fish(k, None));
            }
        }
    }
    // Non-indexed instances follow the scene mesh in the immutable vertex buffer.
    let sites = habitat::bubble_sites(&mesh.vertices);
    let bubble_count = sites.len();
    let opaque_end = mesh.opaque_prefix();
    let canopy = habitat::canopy::bake(&mesh);
    let reflection_start = mesh.append_reflections();
    let outer_start = mesh.indices.len();
    habitat::outer_banks(&mut mesh);
    mesh.vertices.extend(sites);
    validate_mesh(&mesh, &session.state.poses)?;
    let ambient = if habitat_probes {
        session.state.bounce.directional()
    } else {
        Vec::new()
    };
    let source = concat!(
        include_str!("../native/gpu.h"),
        include_str!(concat!(env!("OUT_DIR"), "/layout.h")),
        include_str!("../assets/water.metal"),
        include_str!("../assets/exterior.metal"),
    );
    let shader = if habitat_probes {
        CString::new(format!("#define HABITAT_PROBES 1\n{source}"))
    } else {
        CString::new(source)
    }
    .unwrap();
    let pigment = shrimp::pigment::generate();
    let scene = Scene {
        canopy: canopy.as_ptr(),
        canopy_bytes: canopy.len(),
        ambient: abi::RawMap {
            data: ambient.as_ptr(),
            len: ambient.len(),
        },
        vertices: mesh.vertices.as_ptr(),
        vertex_bytes: std::mem::size_of_val(&mesh.vertices[..]),
        indices: mesh.indices.as_ptr(),
        index_count: mesh.indices.len(),
        sand_end: mesh.sand_end,
        opaque_end,
        shell_start,
        translucent_start,
        tetra_tail_end,
        reflection_start,
        outer_start,
        bubble_count,
        shader: shader.as_ptr(),
        pigment: pigment.as_ptr().cast(),
        pigment_width: shrimp::pigment::WIDTH,
        pigment_height: shrimp::pigment::HEIGHT,
        pigment_layers: shrimp::COUNT,
        state: (&raw mut session).cast(),
    };
    if let Some((dir, compare_modes)) = benchmark {
        benchmark::run(scene, &mut session, &dir, compare_modes)?;
        return Ok(ExitCode::SUCCESS);
    }
    let code = unsafe {
        aquarium_run(
            &scene,
            snapshot.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            smoke,
            samples,
            lightweight,
            std::ptr::null_mut(),
        )
    };
    session.finish_recording()?;
    Ok(if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
fn usage() -> std::io::Result<ExitCode> {
    eprintln!(
        "igarape --benchmark NEW_DIR\nigarape --benchmark-lightweight NEW_DIR\nigarape --compare-benchmarks BEFORE AFTER\nigarape [--habitat-probes] [--lightweight | --msaa 1|4] [--lighting white|evening] [--ssao | --no-ssao] [--snapshot image.png] [--time seconds] [--record file | --replay file [--trace file.csv]] [--outside | --shrimp-view | --fish-view 1|2|3]"
    );
    Ok(ExitCode::from(2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fish_camera_tracks_each_individual_and_wraps_within_its_species() {
        let mut aquarium = Aquarium::without_obstacles();
        let mut poses = aquarium.poses(0.);
        poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
        let mut state = State::new(aquarium, poses, &Mesh::default());
        state.reset();
        assert_eq!(state.frame(1.6).focus[1], 0.);
        for kind in Species::ALL {
            state.focus_fish(kind);
            let group = state.aquarium.group(kind);
            state.step_individual(false);
            assert_eq!(state.selection().number, group.len() as u32);
            state.step_individual(true);
            for (i, id) in group.clone().enumerate() {
                assert_eq!(state.selection().number, i as u32 + 1);
                // Cut directly to each new fish, then let it move in frame.
                let mut previous = None;
                for dt in [0., 0.13, 0.] {
                    state.advance_to(state.time + dt);
                    let f = state.frame(1.6);
                    let [x, y, z, scale] = state.poses[id].center;
                    let [ex, ey, ez, _] = f.eye_time;
                    let [fx, fy, fz, _] = f.forward;
                    let delta = V(x, y, z) - V(ex, ey, ez);
                    let forward = V(fx, fy, fz);
                    let depth = delta.dot(forward);
                    let error = (delta - forward * depth).len();
                    if previous.is_none() {
                        let half_height = depth * f.up_tan[3] / scale;
                        assert!(half_height > if kind == Species::Angel { 0.93 } else { 0.70 });
                        assert!(error < 1e-4);
                    } else if dt == 0. {
                        assert_eq!(previous.as_ref(), Some(&f));
                    }
                    assert!(error < 0.12 * depth);
                    assert!((f.focus[0] - depth - 0.40 * scale).abs() < 1e-5);
                    assert!(f.focus[1] > 0.);
                    previous = Some(f);
                }
                state.step_individual(true);
            }
            assert_eq!(state.selection().number, 1);
            state.step_individual(true);
        }
        state.focus_shrimp();
        let default_focus = state.frame(1.6).focus;
        state.distance = 0.44;
        let close_focus = state.frame(1.6).focus;
        assert!(close_focus[0] < default_focus[0] && close_focus[1] > default_focus[1]);
        assert_eq!(state.selection().count as usize, shrimp::COUNT);
        state.focus_fish(Species::Cardinal);
        assert_eq!(state.selection().number, 2);
        state.reset();
        assert_eq!(state.selection().count, 0);
    }
    #[test]
    fn frame_rejects_bad_output_before_writing_or_advancing() {
        let mut aquarium = Aquarium::without_obstacles();
        let mut poses = aquarium.poses(0.);
        poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
        let mut session = Session::new(State::new(aquarium, poses, &Mesh::default()), true);
        const BYTES: usize = size_of::<Draw>();
        #[repr(align(16))]
        struct Storage([u8; BYTES + 16]);
        let mut storage = Storage([0xa5; BYTES + 16]);
        let dest = storage.0.as_mut_ptr().cast::<Draw>();
        for (ptr, bytes) in [
            (std::ptr::null_mut(), BYTES),
            (dest, BYTES - 1),
            (dest, BYTES + 1),
            (dest.wrapping_byte_add(1), BYTES),
        ] {
            assert!(!unsafe { aqua_frame(&mut session, 0.125, 1.6, ptr, bytes) });
        }
        assert_eq!(storage.0, [0xa5; BYTES + 16]);
        assert_eq!(session.state.time, 0.);
        let mut draw = std::mem::MaybeUninit::<Draw>::uninit();
        assert!(unsafe { aqua_frame(&mut session, 0.125, 1.6, draw.as_mut_ptr(), BYTES) });
        let draw = unsafe { draw.assume_init() };
        assert_eq!(draw.frame, session.state.frame(1.6));
        assert_eq!(draw.rig_bytes, shrimp::COUNT * size_of::<abi::ShrimpRig>());
        assert_eq!(draw.rigs, session.state.legs.as_ptr());
        assert_eq!(
            draw.pose_bytes,
            session.state.poses.len() * size_of::<Pose>()
        );
        assert_eq!(draw.poses, session.state.poses.as_ptr());
    }

    #[test]
    fn pose_transfer_crosses_the_old_inline_limit() {
        for slots in [85, 86] {
            let poses = vec![Pose::default(); slots];
            let mut mesh = Mesh::default();
            let mut skin = mesh::Skin::new(0, V::UP);
            skin.animal = (slots - 1) as i16;
            mesh.vertices.push(skin.v(V::default(), V::UP, 0., 0., 0.));
            validate_mesh(&mesh, &poses).unwrap();
            mesh.vertices[0].animal = slots as f32;
            assert!(validate_mesh(&mesh, &poses).is_err());
        }
    }

    #[test]
    fn generated_scene_matches_metal_layout_and_bounds() {
        assert_eq!(size_of::<abi::Vertex>(), 64);
        assert_eq!(size_of::<Pose>(), 80);
        assert_eq!(size_of::<Frame>(), 128);
        assert_eq!(
            size_of::<abi::ShrimpRig>(),
            size_of::<[f32; 4]>()
                * (abi::LEGS * abi::JOINTS + 2 + abi::FEELERS * abi::FEELER_NODES)
        );
        let mut mesh = Mesh::default();
        let mut aquarium = Aquarium::with_habitat(&mut mesh);
        let fish_count = aquarium.poses(0.).len();
        shrimp::build(&mut mesh, fish_count);
        food::build(&mut mesh, fish_count + shrimp::COUNT);
        let shell_start = mesh.indices.len();
        let opaque_end = mesh.opaque_prefix();
        shrimp::build_shells(&mut mesh, fish_count);
        let translucent_start = mesh.indices.len();
        let tetra_tail_end = aquarium.build_translucent_fins(&mut mesh);
        assert!((1..opaque_end).contains(&mesh.sand_end));
        assert!(opaque_end < shell_start);
        assert_eq!(opaque_end % 3, 0);
        let first_blended = mesh.vertices[mesh.indices[opaque_end] as usize];
        assert_eq!((first_blended.material, first_blended.tint.1), (8., 3.));
        assert_eq!(mesh.sand_end % 3, 0);
        assert_ne!(
            mesh.vertices[mesh.indices[mesh.sand_end] as usize].material,
            0.
        );
        assert!(tetra_tail_end > translucent_start);
        let fin_end = mesh.indices.len();
        shrimp::build_appendages(&mut mesh, fish_count);
        shrimp::build_pleopods(&mut mesh, fish_count);
        // Held morsels occlude the claws. Only translucent fins and shrimp parts
        // belong to the read-only depth pass.
        for (index, &vertex) in mesh.indices.iter().enumerate() {
            let v = &mesh.vertices[vertex as usize];
            let material = v.material;
            assert_eq!(
                material == 8. && v.tint.1 != 3.,
                (translucent_start..fin_end).contains(&index)
            );
            if index < opaque_end {
                assert!(material < 8. || (9.0..=12.0).contains(&material));
            }
            if index < mesh.sand_end {
                assert_eq!(material, 0.);
                assert_eq!(v.tint.0, 1.);
            }
            assert_eq!(
                material == 8. && v.tint.1 == 1. && matches!(v.tint.0, 5. | 6.),
                (translucent_start..tetra_tail_end).contains(&index)
            );
            assert_eq!(
                material == 13.
                    || material == shrimp::EYESTALK as f32
                    || material == shrimp::ANTENNAL_SCALE as f32,
                (shell_start..translucent_start).contains(&index)
            );
            assert_eq!(
                (15.0..=18.0).contains(&material)
                    || material == shrimp::MOUTH_CUTICLE as f32
                    || (material == 8. && matches!(v.tint.1, 0. | 1. | 2. | 4. | 5.)),
                index >= translucent_start
            );
        }
        let poses = vec![Pose::default(); fish_count + shrimp::COUNT + food::SLOTS];
        let original = mesh.indices.len();
        let mirror = mesh.append_reflections();
        assert_eq!(mirror, original);
        assert_eq!((mesh.indices.len() - mirror) % 3, 0);
        let mut reflected = [false; 21];
        for &id in &mesh.indices[mirror..] {
            let material = mesh.vertices[id as usize].material as usize;
            assert!(matches!(material, 1..=7 | 11 | 12 | 20));
            reflected[material] = true;
        }
        assert!(reflected[3] && reflected[20]);
        validate_mesh(&mesh, &poses).unwrap();
        assert!(
            mesh.vertices
                .iter()
                .all(|v| v.p.len().is_finite() && v.n.len().is_finite())
        );
        let mut feeler = *mesh.vertices.iter().find(|v| v.material == 15.).unwrap();
        let slot = feeler.jaw_gill[0];
        for indices in [
            [slot + abi::FEELERS as f32, 0.],
            [slot, abi::FEELER_NODES as f32],
            [slot, 1.5],
        ] {
            feeler.jaw_gill = indices;
            assert!(!shrimp::valid_indices(&feeler, fish_count));
        }
        let leg = mesh
            .vertices
            .iter()
            .position(|v| v.material == 16.)
            .unwrap();
        mesh.vertices[leg].uv[0] = (shrimp::COUNT * abi::LEGS) as f32;
        assert!(validate_mesh(&mesh, &poses).is_err());
        for t in [0., 20., 125., 3200.] {
            assert!(aquarium.poses(t).iter().all(|p| {
                p.center
                    .into_iter()
                    .chain(p.attitude)
                    .chain(p.pelvic)
                    .chain(p.gaze)
                    .all(f32::is_finite)
            }));
        }
    }
}
