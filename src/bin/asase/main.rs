//! 朝の浅瀬 — metres, Y up, water surface at zero.
mod action;
mod bank;
mod camera;
mod capture;
mod charts;
mod effects;
mod input;
mod observation;
mod power_shadow;
#[cfg(windows)]
mod packet_check;
#[cfg(not(windows))]
mod report;
mod scenery;
mod shader;
mod texture;
mod transfer;
mod visibility;
mod walk;

use abi::{Frame, Vertex};
use action::Action;
use igarape::{abi, four, life, math, mesh, street, tracking};
use input::Pad;
use math::V;
use mesh::Mesh;
use observation::View;
use scenery::SHADER;
use std::{
    ffi::{CString, c_char},
    process::ExitCode,
};

include!(concat!(env!("OUT_DIR"), "/layout.rs"));
const fn raw_map(bytes: &'static [u8]) -> abi::RawMap {
    abi::RawMap {
        data: bytes.as_ptr(),
        len: bytes.len(),
    }
}

const IMAGES: abi::ShoreImages = abi::ShoreImages {
    concrete: texture::png!("asase_concrete.png"),
    zinc: texture::png!("asase_zinc.png"),
    plates: texture::png!("asase_plates.png"),
    asphalt: texture::png!("asase_asphalt.png"),
    silt: texture::png!("asase_silt.png"),
    bark: texture::png!("asase_bark.png"),
    humus: texture::png!("asase_humus.png"),
    danchi: texture::png!("asase_danchi.png"),
    sprigs: texture::png!("asase_sprigs.png"),
    cuticle: texture::png!("asase_cuticle.png"),
    fallen: texture::png!("asase_fallen.png"),
    canopy: texture::png!("asase_canopy.png"),
    relief: raw_map(&[]),
    probes: raw_map(&[]),
    power_shadow: raw_map(&[]),
};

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
        if x == 0. && z == 0. {
            return;
        }
        let right = self.axes().0;
        let previous = self.target;
        let shift = right * x + V::UP.cross(right) * z;
        self.target.0 = (self.target.0 + shift.0).clamp(-3.98, 3.98);
        self.target.2 = (self.target.2 + shift.2).clamp(-9., 9.);
        if self.target != previous {
            self.follow = None;
        }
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
    fn acquire(&mut self, poses: &life::Poses) {
        if let Some(i) = self.follow {
            self.center_on(poses.body(i).center);
        }
    }
    fn center_on(&mut self, anchor: V) {
        // Approximate depth for orbit placement. The final aim is refracted
        // from the actual eye position once the orbit is known.
        self.target = V(anchor.0, anchor.1 * 0.72, anchor.2);
    }
}
// Time-dependent draw data is sampled only by a simulation tick.
struct SurfaceMotion {
    wakes: [abi::Wake; abi::SWIM_WAKES],
    plumes: [abi::Plume; abi::SILT_CAPACITY],
    plume_count: usize,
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
    details: effects::Details,
    grain_off: bool,
    spill_off: bool,
    adaptation_off: bool,
    focus_drift_off: bool,
    dof_off: bool,
    surface: Option<SurfaceMotion>,
    ring: [f32; 4],
}

type Subject = State;
type Command = Action;
impl State {
    fn start_view(&mut self, index: u32) {
        self.walk = match index {
            5 => Some(walk::Walk::default()),
            6 => Some(walk::Walk::sky_view()),
            7 => Some(walk::Walk::pole_view()),
            8..=12 | 14..=16 | 18..=20 => Some(walk::Walk::verge_view(index)),
            _ => None,
        };
        self.camera.preset(index);
    }

    const APP: &'static str = "asase";
    fn valid_start(view: u32, time: Option<f64>) -> bool {
        view <= 20 && time.is_some()
    }
    fn trace(&mut self) -> capture::Trace<'_> {
        let subject = match self.camera.follow.filter(|_| self.walk.is_none()) {
            Some(i) => {
                let (species, id) = capture::body_id(i);
                format!("{species}-{id}")
            }
            None => String::new(),
        };
        capture::Trace {
            mode: if self.walk.is_some() { "walk" } else { "orbit" },
            subject,
            poses: &self.poses,
            sampled: 0..life::COUNT,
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

    fn tick(&mut self, dt: f32, aspect: f32) {
        let scene_dt = if self.frozen { 0. } else { dt };
        self.time += scene_dt as f64;
        let t = self.time as f32;
        let sample = scene_dt > 0. || self.surface.is_none();
        let controls = self.controls(dt);
        if controls.zoom != 0. {
            self.zoom(controls.zoom);
        }
        if sample {
            self.alarms.advance_encounters(t, &self.touch);
        }
        if let Some(walk) = &mut self.walk {
            walk.turn(controls.turn.0 * 2.45, -controls.turn.2 * 1.72);
            if let Some((source, step)) =
                walk.advance(dt, controls.movement, t, self.frozen, &self.water)
            {
                self.alarms.step(source, step.time, step.strength);
            }
        }
        if sample {
            self.sample_scene(t);
        }
        self.update_camera(controls, dt, scene_dt, aspect);
    }

    fn sample_scene(&mut self, t: f32) {
        self.alarms
            .sample_on_bed(&mut self.poses, t, Some(&mut self.touch));
        let wakes = self.history.sample(&self.alarms, &self.poses, t);
        let mut plumes = [abi::Plume::default(); abi::SILT_CAPACITY];
        let plume_count = self.sediment.sample(&self.alarms, t, &mut plumes);
        self.surface = Some(SurfaceMotion {
            wakes,
            plumes,
            plume_count,
        });
    }

    fn draw(&self) -> Option<abi::ShoreDraw> {
        let surface = self.surface.as_ref()?;
        Some(abi::ShoreDraw {
            model: transfer::model(self.frame()?, &self.poses),
            waves: self.foot_waves(),
            wakes: surface.wakes,
            shadows: self.poses.shadows(),
            plumes: surface.plumes,
            plume_count: surface.plume_count,
        })
    }

    fn focus_distance(&self) -> f32 {
        self.observation.candidate.map_or(0., |v| v.focus)
    }

    #[cfg(test)]
    fn advance(&mut self, dt: f32, aspect: f32) -> Frame {
        self.tick(dt, aspect);
        self.observation.accept();
        self.frame().unwrap()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shore_accept_view(state: *mut State) {
    unsafe { &mut *state }.observation.accept();
}

#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_walking(state: *const State) -> bool {
    unsafe { &*state }.walk.is_some()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shore_can_resume(state: *const State) -> bool {
    unsafe { &*state }.observation.back.is_some()
}

// The native run loop is synchronous on the main thread. The host copies
// geometry once, and the frame/pose bytes before returning to the run loop.
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_event(state: *mut State, action: u32, x: f32, y: f32) -> bool {
    let state = unsafe { &mut *state };
    if let Some(action) = Action::decode(action)
        && x.is_finite()
        && y.is_finite()
    {
        state.event(action, x, y);
    }
    state.walk.is_some()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_effect_enabled(state: *const State, action: u32) -> bool {
    let state = unsafe { &*state };
    match Action::decode(action) {
        Some(Action::Bounce) => state.details.bounce(),
        Some(Action::Probes) => state.details.probes(),
        Some(Action::Micro) => state.details.micro(),
        Some(Action::Grain) => !state.grain_off,
        Some(Action::Spill) => !state.spill_off,
        Some(Action::Adaptation) => !state.adaptation_off,
        Some(Action::FocusDrift) => !state.focus_drift_off,
        Some(Action::DepthOfField) => !state.dof_off,
        _ => false,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_focus_mix(state: *const State) -> f32 {
    unsafe { &*state }.focus_mix()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn shore_focus_distance(state: *const State) -> f32 {
    unsafe { &*state }.focus_distance()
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
unsafe extern "C" fn shore_tick(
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
        s.tick(dt, aspect);
        s.draw()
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
        #[cfg(windows)] shore: *const [u8; 4],
        #[cfg(not(windows))] shore: *const [u8; 2],
        width: usize,
        height: usize,
        bounce: *const u8,
        bounce_bytes: usize,
        png: *const c_char,
        recorder: *mut std::ffi::c_void,
    ) -> i32;
}
fn run() -> Result<(), String> {
    let (args, mut recorder) = capture::arguments(std::env::args_os().skip(1).collect())?;
    let mut args = args.into_iter().peekable();
    match (args.len(), args.peek().and_then(|a| a.to_str())) {
        (1, Some("--check-bakes")) => return bank::check_all(),
        (3, Some("--record-bake")) => {
            args.next();
            let name = args.next().unwrap();
            return bank::record(
                name.to_str().ok_or("invalid product name")?,
                args.next().unwrap().as_ref(),
            );
        }
        _ => {}
    }
    let mut enable_probes = true;
    let mut micro = true;
    while let Some(arg) = args.peek() {
        match arg.to_str() {
            Some("--no-probes") => enable_probes = false,
            Some("--no-micro") => micro = false,
            _ => break,
        }
        args.next();
    }
    let mut bounce = None;
    let no_bounce = args.peek().is_some_and(|a| a == "--no-bounce");
    if no_bounce {
        args.next();
    } else if args.peek().is_some_and(|a| a == "--bank-light") {
        args.next();
        bounce = Some(args.next().ok_or("--bank-light FILE")?);
    } else if args
        .peek()
        .is_some_and(|a| a == "--export-bank" || a == "--export-light")
    {
        let area = if args.next().unwrap() == "--export-bank" {
            bank::Area::Bank
        } else {
            match args.next().as_deref().and_then(|s| s.to_str()) {
                Some("street") => bank::Area::Street,
                Some("estate") => bank::Area::Estate,
                _ => return Err("expected street or estate".into()),
            }
        };
        let usage = "--export-bank NEW_FILE or --export-light street|estate NEW_FILE";
        let file = args.next().ok_or(usage)?;
        if args.next().is_some() {
            return Err(usage.into());
        }
        let (mut scene, _) = igarape::scene::shore()?;
        return bank::export(
            &mut scene.mesh,
            scene.ranges.animals_start,
            file.as_ref(),
            area,
        );
    }
    let mut state = State::default();
    let mut png = None;
    let usage = "asase [--no-probes] [--no-micro] [--no-bounce | --bank-light FILE] [--snapshot PATH] [--view 0..20] [--time SECONDS] \
                 [--no-grain] [--no-spill] [--no-adaptation] [--no-focus-drift] [--no-dof]";
    // The geometry study opens on the road. Keep snapshots and tapes independent.
    #[cfg(windows)]
    if std::env::args_os().len() == 1 {
        state.start_view(5);
    }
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
                    .filter(|&v| v <= 20)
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
    let mut m = scene.mesh;
    let end = scene.ranges.animals_start;
    let (lightmap, probes) = if no_bounce {
        (None, &[] as &[u8])
    } else if let Some(p) = bounce {
        (
            Some(bank::load(
                &mut m,
                end,
                p.as_ref(),
                recorder.as_ref().map(|r| r.folder()),
            )?),
            &[] as &[u8],
        )
    } else {
        bank::bundled(&mut m, end)
    };
    state.touch = life::Touch::new(stones);
    state.alarms = life::Alarms::on_bed(&state.touch);
    state.water = street::shoreline::build(&m, scene.ranges.animals_start);
    state.visibility = visibility::Visibility::build(&m);
    let mut images = IMAGES;
    // Borrowed through shore_run, alongside the other startup images.
    let coverage = power_shadow::bake(&m, scene.ranges.foliage_start, camera::sun());
    images.power_shadow = abi::RawMap {
        data: coverage.as_ptr(),
        len: coverage.len(),
    };
    let mut defines = String::new();
    if lightmap.is_some() {
        defines.push_str("#define BANK_LIGHT 1\n");
    }
    if enable_probes && !probes.is_empty() {
        images.probes = raw_map(probes);
        defines.push_str("#define PROBE_LIGHT 1\n");
    }
    let relief = if micro { bank::surface() } else { &[] };
    images.relief = raw_map(relief);
    state.details.maps = lightmap.is_some();
    state.details.probes = images.probes.len != 0;
    state.details.micro = !relief.is_empty();
    if let Some(r) = &mut recorder {
        r.asset("maps", lightmap.as_deref().unwrap_or_default());
        r.asset("probes", if enable_probes { probes } else { &[] });
        r.asset("micro", relief);
        r.check_inputs()?;
    }
    let shader = CString::new(format!("{defines}{SHADER}")).unwrap();
    #[cfg(windows)]
    let shoreline = state.water.windows_pixels(&m, end);
    let status = unsafe {
        shore_run(
            (&raw mut state).cast(),
            shader.as_ptr(),
            m.vertices.as_ptr(),
            m.vertices.len(),
            m.indices.as_ptr(),
            &scene.ranges,
            &images,
            #[cfg(windows)]
            shoreline.as_ptr(),
            #[cfg(not(windows))]
            state.water.pixels().as_ptr(),
            street::shoreline::WIDTH,
            street::shoreline::HEIGHT,
            lightmap.as_ref().map_or(std::ptr::null(), |b| b.as_ptr()),
            lightmap.as_ref().map_or(0, Vec::len),
            png.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            capture::context(&mut recorder),
        )
    };
    if status == 0 {
        if let Some(mut r) = recorder {
            r.finish()?;
        }
        Ok(())
    } else {
        Err("浅瀬を描画できませんでした".into())
    }
}
fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--check-shaders"]) {
        unsafe extern "C" {
            fn shore_check_shaders(source: *const c_char) -> i32;
        }
        let source = format!("#define BANK_LIGHT 1\n#define PROBE_LIGHT 1\n{SHADER}");
        #[cfg(windows)]
        if !packet_check::verify(&source) {
            return ExitCode::FAILURE;
        }
        let source = CString::new(source).unwrap();
        // SAFETY: the native check borrows the terminated source only during this call.
        return if unsafe { shore_check_shaders(source.as_ptr()) } == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    #[cfg(not(windows))]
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
        transfer::rejects_invalid_output(|ptr, n| unsafe { shore_tick(&mut s, 0.1, 1.6, ptr, n) });
        transfer::rejects_invalid_output(|ptr, n| unsafe { shore_tracks(&mut s, ptr, n) });
        let mut out = std::mem::MaybeUninit::uninit();
        let bytes = size_of::<abi::ShoreDraw>();
        unsafe {
            assert!(!shore_tick(
                std::ptr::null_mut(),
                0.1,
                1.6,
                out.as_mut_ptr(),
                bytes
            ));
            assert!(!shore_tick(&mut s, 0.1, 0., out.as_mut_ptr(), bytes));
            assert!(!shore_tick(&mut s, f32::NAN, 1.6, out.as_mut_ptr(), bytes));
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
        assert!(unsafe { shore_tick(&mut s, 0., 1.6, out.as_mut_ptr(), bytes) });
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
        assert!(unsafe { shore_tick(&mut s, 0.1, 1.6, next.as_mut_ptr(), bytes) });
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
        s.event(Action::Pause, 0., 0.);
        let initial = s.advance(0., 1.5);
        assert!(initial.light[3] > 0.);
        s.event(Action::Grain, 0., 0.);
        let mut off = s.advance(0.05, 1.5);
        assert_eq!(off.light[3], 0.);
        off.light[3] = initial.light[3];
        assert_eq!(off, initial);
        s.event(Action::Sunrise, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light[3], 0.);
        s.event(Action::Grain, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light[3], initial.light[3]);
    }

    #[test]
    fn sky_spill_is_independent_of_grain_and_solar_bloom() {
        let mut s = State::default();
        s.event(Action::Sunrise, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        let original = s.advance(0., 1.5);
        assert!(original.focus[2] > 0. && original.light_right[1] > 0.);
        s.event(Action::Spill, 0., 0.);
        let mut off = s.advance(0.05, 1.5);
        assert_eq!(off.light_right[1], 0.);
        off.light_right[1] = original.light_right[1];
        assert_eq!(off, original);
        s.event(Action::Grain, 0., 0.);
        s.event(Action::Swimmer, 0., 0.);
        assert_eq!(s.advance(0., 1.5).light_right[1], 0.);
        s.event(Action::Spill, 0., 0.);
        let on = s.advance(0., 1.5);
        assert!(on.light_right[1] > 0.);
        assert_eq!(on.light[3], 0.);
    }

    #[test]
    fn adaptation_toggle_leaves_the_scene_clock_and_other_effects_alone() {
        let mut s = State::default();
        let enabled = |s: &State, id| unsafe { shore_effect_enabled(s, id) };
        assert!(enabled(&s, Action::Adaptation as u32));
        s.event(Action::Pause, 0., 0.);
        let original = s.advance(0., 1.5);
        s.event(Action::Adaptation, 0., 0.);
        assert_eq!(original, s.advance(0.05, 1.5));
        s.event(Action::Sunrise, 0., 0.);
        assert!(!enabled(&s, Action::Adaptation as u32));
        assert!(enabled(&s, Action::Grain as u32) && enabled(&s, Action::Spill as u32));
        s.event(Action::Spill, 0., 0.);
        s.event(Action::Adaptation, 0., 0.);
        assert!(enabled(&s, Action::Adaptation as u32) && !enabled(&s, Action::Spill as u32));
    }

    #[test]
    fn lens_tracks_apparent_depth_and_switches_to_metering_for_walks() {
        let mut s = State::default();
        let enabled = |s: &State| unsafe { shore_effect_enabled(s, Action::DepthOfField as u32) };
        assert!(enabled(&s));
        for preset in [Action::Swimmer, Action::Crawler] {
            s.event(preset, 0., 0.);
            let mut max_offset = 0_f32;
            for _ in 0..90 {
                let frame = s.advance(1. / 30., 1.5);
                let [x, y, z, _] = frame.eye_time;
                let [u, v, w, _] = frame.forward;
                let V(a, b, c) = s.poses.body(s.camera.follow.unwrap()).center;
                let mu = (V(x, y, z) - V(a, b, c)).unit().1;
                let apparent = V(a, b * mu / (0.7778 + mu * mu).sqrt(), c);
                let offset = apparent - V(x, y, z) - V(u, v, w) * s.focus_distance();
                // The plane passes through the swimmer even when its image
                // no longer coincides with the optical axis.
                assert!(offset.dot(V(u, v, w)).abs() < 1e-5);
                max_offset = max_offset.max(offset.len());
            }
            if preset == Action::Swimmer {
                assert!(max_offset > 0.02 && max_offset < 0.10);
            } else {
                assert!(max_offset < 1e-5);
            }
        }
        s.event(Action::Pause, 0., 0.);
        let original = s.advance(0., 1.5);
        let drift = s.focus_mix();
        s.event(Action::DepthOfField, 0., 0.);
        assert!(!enabled(&s));
        assert_eq!(original, s.advance(0.05, 1.5));
        assert_eq!(drift, s.focus_mix());
        s.event(Action::Walk, 0., 0.);
        s.advance(0., 1.5);
        assert_eq!(s.focus_distance(), 0.);
        assert!(!enabled(&s));
        s.event(Action::DepthOfField, 0., 0.);
        assert!(enabled(&s));
        s.event(Action::Walk, 0., 0.);
        s.advance(0., 1.5);
        assert!(s.focus_distance() > 0.);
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
        s.event(Action::Sunrise, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        let original = s.advance(0., 1.5);
        let mix = s.focus_mix();
        s.event(Action::FocusDrift, 0., 0.);
        assert_eq!(s.focus_mix(), 0.);
        assert_eq!(s.advance(0.05, 1.5), original);
        s.event(Action::FocusDrift, 0., 0.);
        assert_eq!(s.focus_mix(), mix);
        assert_eq!(s.advance(0.05, 1.5), original);
    }

    #[test]
    fn bloom_follows_the_sun_across_the_view_edge() {
        let mut s = State::default();
        s.event(Action::Swimmer, 0., 0.);
        assert_eq!(s.advance(0., 1.5).focus[2], 0.);
        s.event(Action::Sunrise, 0., 0.);
        assert!(s.advance(0., 1.5).focus[2] > 0.);
        // Tilt down until the sun itself is just above the top edge.
        s.event(Action::Look, 0., 215.);
        let edge = s.advance(0., 1.5);
        let vec = |v: [f32; 4]| V(v[0], v[1], v[2]);
        let sun = vec(edge.light);
        assert!(sun.dot(vec(edge.up_tan)) > edge.up_tan[3] * sun.dot(vec(edge.forward)));
        assert!(edge.focus[2] > 0.);
        s.event(Action::Look, 0., 260.);
        assert_eq!(s.advance(0., 1.5).focus[2], 0.);
    }

    #[test]
    fn walking_keeps_shadow_scale_stable_while_the_eye_bobs() {
        let mut s = State::default();
        s.event(Action::Walk, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(Action::Keys, 4., 0.);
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
        s.event(Action::Pole, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(Action::Keys, 8., 0.);
        s.event(Action::Look, 90., 10.);
        s.advance(0.1, 1.5);
        s.event(Action::Pole, 0., 0.);
        let end = s.advance(0., 1.5);
        assert_eq!(start.forward, end.forward);
        assert_eq!(start.eye_time[..3], end.eye_time[..3]);
        assert_eq!(s.keys, 0);
    }

    #[test]
    fn pad_drift_does_not_release_tracking_or_change_the_lens() {
        let mut s = State::default();
        s.event(Action::Swimmer, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        let before = s.advance(0., 1.5);
        s.event(Action::Stick, 0.08, -0.1);
        s.event(Action::Aim, 0.09, 0.1);
        s.event(Action::Triggers, 0.02, 0.);
        assert_eq!(before, s.advance(0.1, 1.5));
        assert_eq!(s.camera.follow, Some(0));
        s.event(Action::Stick, 0.4, 0.);
        s.advance(0.1, 1.5);
        assert!(s.camera.follow.is_none());
    }

    #[test]
    fn pad_walking_scales_with_stick_and_never_exceeds_keyboard_pace() {
        let travel = |x, y| {
            let mut s = State::default();
            s.event(Action::Walk, 0., 0.);
            s.event(Action::Stick, x, y);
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
    fn calibrated_aim_keeps_a_slow_pan_and_stops_on_release() {
        for view in [Action::Walk, Action::Swimmer] {
            let mut s = State::default();
            s.event(view, 0., 0.);
            s.event(Action::Pause, 0., 0.);
            let dt = 1. / 60.;
            let start = s.advance(0., 1.5);
            for _ in 0..300 {
                s.event(Action::CalibratedAim, 0.025, -0.01);
                s.advance(dt, 1.5);
            }
            s.event(Action::CalibratedAim, 0., 0.);
            let stopped = s.advance(0., 1.5);
            assert_ne!(start.forward, stopped.forward);
            for _ in 0..120 {
                assert_eq!(s.advance(dt, 1.5).forward, stopped.forward);
            }
        }
    }

    #[test]
    fn pad_look_and_zoom_follow_elapsed_time_and_clear_on_focus_loss() {
        let mut s = State::default();
        s.event(Action::Walk, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        let start = s.advance(0., 1.5);
        s.event(Action::Aim, 0.7, 0.7);
        s.event(Action::Triggers, 0., 1.);
        assert_eq!(start, s.advance(0., 1.5));
        let moved = s.advance(0.1, 1.5);
        assert!(moved.forward[0] > start.forward[0]);
        assert!(moved.forward[1] > start.forward[1]);
        assert!(moved.up_tan[3] < start.up_tan[3]);
        s.event(Action::Stick, 0., 1.);
        s.event(Action::ClearControls, 0., 0.);
        assert_eq!(moved, s.advance(0.1, 1.5));
        s.event(Action::Triggers, 1., 0.);
        assert!(s.advance(0.1, 1.5).up_tan[3] > moved.up_tan[3]);
    }

    #[test]
    fn orbit_stays_inside_kerbs_and_above_water() {
        let mut s = State::default();
        for i in [
            Action::Reset,
            Action::Swimmer,
            Action::Crawler,
            Action::Overview,
            Action::Street,
        ] {
            s.event(i, 0., 0.);
            for _ in 0..40 {
                s.event(Action::Look, 60., -30.);
                let f = s.advance(0.1, 1.6);
                assert!(f.eye_time[0].abs() < 4.3 && f.eye_time[1] > 0.01);
            }
        }
    }
    #[test]
    fn freeze_keeps_camera_live() {
        let mut s = State::default();
        s.event(Action::Pause, 0., 0.);
        let first = s.advance(0., 1.5);
        assert_eq!(first, s.advance(0.1, 1.5));
        s.event(Action::Zoom, -0.5, 0.);
        assert_ne!(first, s.advance(0.1, 1.5));
    }

    #[test]
    fn tracking_wraps_within_species_and_walking_releases_it() {
        let mut s = State::default();
        for (key, start, end) in [
            (Action::Swimmer, 0, life::SWIMMERS),
            (Action::Crawler, life::SWIMMERS, life::COUNT),
        ] {
            s.event(key, 0., 0.);
            s.event(Action::Previous, 0., 0.);
            assert_eq!(s.camera.follow, Some(end - 1));
            s.event(Action::Next, 0., 0.);
            assert_eq!(s.camera.follow, Some(start));
            let frame = s.advance(0.1, 1.6);
            assert_eq!(frame.light_right[0], s.poses.body(start).center.0);
            s.event(Action::Keys, 8., 0.);
            s.advance(0.1, 1.6);
            assert!(s.camera.follow.is_none());
            s.event(Action::Keys, 0., 0.);
        }
    }

    #[test]
    fn tapping_while_paused_waits_for_the_water_to_move() {
        let mut s = State {
            time: 17.65,
            ..State::default()
        };
        s.event(Action::Swimmer, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        s.advance(0., 1.);
        let here = s.poses.swimmers[0].center;
        s.event(Action::Tap, 0., 0.);
        s.advance(2., 1.);
        assert_eq!(s.poses.swimmers[0].center, here);
        s.event(Action::Pause, 0., 0.);
        for _ in 0..120 {
            s.advance(1. / 60., 1.);
        }
        assert!(s.poses.swimmers[0].center.0 - here.0 > 0.08);
        let V(x, _, z) = s.poses.swimmers[0].center;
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
        s.event(Action::Tap, -0.5906173, 0.2530237);
        assert_eq!(prior, s.ring);
    }

    #[test]
    fn only_submerged_pavement_takes_a_ripple() {
        let mut s = State::default();
        s.advance(0.1, 1.6);
        s.event(Action::Tap, 0., 0.);
        let [x, z, _, active] = s.ring;
        assert_eq!(active, 1.);
        assert!(street::height(x, z) < 0.);
        s.camera.target = V(0., 0., 9.99);
        s.advance(0.1, 1.6);
        s.event(Action::Tap, 0., 0.);
        assert_eq!(s.ring[2], 0.1);
    }

    #[test]
    fn leaving_walk_restores_view_and_releases_input() {
        let mut s = State::default();
        s.event(Action::Swimmer, 0., 0.);
        s.event(Action::Pause, 0., 0.);
        let before = s.advance(0., 1.6);
        s.event(Action::Walk, 0., 0.);
        s.event(Action::Look, 100., 50.);
        s.event(Action::Keys, 8., 0.);
        assert_ne!(before, s.advance(0.1, 1.6));
        s.event(Action::ClearControls, 0., 0.);
        let stopped = s.advance(0., 1.6);
        assert_eq!(s.keys, 0);
        assert_eq!(stopped.eye_time[2], s.advance(0.1, 1.6).eye_time[2]);
        s.event(Action::Walk, 0., 0.);
        assert_eq!(before, s.advance(0., 1.6));
        s.event(Action::Walk, 0., 0.);
        s.event(Action::Overview, 0., 0.);
        assert!(s.walk.is_none() && s.camera.follow.is_none());
    }
}
