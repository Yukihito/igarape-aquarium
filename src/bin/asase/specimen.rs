//! Orthographic inspection of the same mesh, materials and rig as 浅瀬.
mod capture;
#[cfg(not(windows))]
mod export;
#[cfg(not(windows))]
mod landmarks;
mod shader;
mod texture;
mod transfer;

use abi::{Frame, Vertex};
use igarape::{abi, four, life, math, mesh};
use life::Mount;
use math::V;
use mesh::Mesh;
use std::{
    ffi::{CString, c_char},
    process::ExitCode,
};
include!(concat!(env!("OUT_DIR"), "/layout.rs"));

#[cfg(windows)]
const SHADER: &str = concat!(
    shader::animals!(12),
    include_str!("../../../assets/shaders/specimen.h"),
    include_str!("../../../native/windows/specimen.hlsl"),
);
#[cfg(not(windows))]
const SHADER: &str = concat!(
    shader::animals!(12),
    include_str!("../../../assets/shaders/specimen.h"),
    include_str!("../../../assets/specimen.metal"),
);
const CUTICLE: abi::Png = texture::png!("asase_cuticle.png");

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Species {
    #[default]
    Anomalocaris,
    Pikaia,
    Trilobite,
}

impl Species {
    // Use the same pose slots for CPU picking and both Metal passes.
    fn animal(self) -> f32 {
        match self {
            Self::Anomalocaris => 0.,
            Self::Pikaia => life::PREY_SLOT as f32,
            Self::Trilobite => life::SWIMMERS as f32,
        }
    }

    // Keep the orbit and shadow map in comparable units for all three mounts.
    fn scale(self) -> f32 {
        match self {
            Self::Anomalocaris => 1.,
            Self::Pikaia => 12.,
            Self::Trilobite => 2.72,
        }
    }
}

struct Camera {
    center: V,
    right: V,
    up: V,
    zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        let toward = V(0.29, 0.77, -0.57).unit();
        let right = V::UP.cross(toward).unit();
        Self {
            center: V(-0.01, 0., 0.),
            right,
            up: toward.cross(right),
            zoom: 1.,
        }
    }
}
impl Camera {
    fn preset(&mut self, id: u32) {
        *self = Self::default();
        match id {
            2 => {
                self.center = V(0.132, 0.003, 0.);
                self.rotate(0.21, 0., 0.);
                self.zoom = 2.36;
            }
            3 => {
                self.center = V(-0.165, 0., 0.);
                self.zoom = 2.65;
            }
            7 => {
                self.right = V(1., 0., 0.);
                self.up = V(0., 0.27, 0.96).unit();
                self.center = V(0.163, -0.014, 0.036);
                self.zoom = 2.92;
            }
            4..=6 => {
                self.right = V(-1., 0., 0.);
                self.up = match id {
                    4 => V(0., 0., 1.),
                    5 => V::UP,
                    _ => V(0., 0., -1.),
                };
            }
            _ => {}
        }
    }
    fn mount(&mut self, id: u32, species: Species) {
        self.preset(id);
        match species {
            Species::Anomalocaris => return,
            Species::Trilobite => {
                // The origin is at the bed. Orbit through the shell instead.
                let (center, zoom, yaw, elevation) = match id {
                    0 => (V(0., 0.007, 0.), 1.19, 0.16, 0.28),
                    9 => (V(0., 0.009, 0.), 1.79, 0., 0.11),
                    1 => (V(0., 0.007, 0.), 1.02, 0.26, 0.80),
                    2 => (V(0.027, 0.008, 0.), 2.08, 0.47, 0.51),
                    3 => (V(-0.027, 0.006, 0.), 2.23, -0.37, 0.56),
                    _ => (V(0., 0.007, 0.), 1.04, 0., 0.),
                };
                if id <= 3 || id == 9 {
                    self.right = V(-1., 0., 0.);
                    self.up = V::UP;
                    self.rotate(-yaw, -elevation, 0.);
                }
                self.center = center * species.scale();
                self.zoom = zoom;
                return;
            }
            Species::Pikaia => {}
        }
        self.center = V::default();
        if id <= 3 {
            self.right = V(-1., 0., 0.);
            self.up = V::UP;
            self.rotate(-0.15, 0.24, 0.);
        }
        match id {
            2 => {
                self.center = V(0.158, 0., 0.);
                self.zoom = 3.42;
            }
            3 => {
                self.center = V(-0.132, 0., 0.);
                self.zoom = 2.85;
            }
            _ => self.zoom = 1.07,
        }
    }
    // Screen coordinates in units of half the window height, Y up.
    fn half_height(&self, aspect: f32) -> f32 {
        (0.266 / aspect).max(0.155) / self.zoom
    }
    fn plane(&self, x: f32, y: f32, aspect: f32) -> V {
        self.center + (self.right * x + self.up * y) * self.half_height(aspect)
    }
    fn zoom_at(&mut self, x: f32, y: f32, delta: f32, aspect: f32) {
        let point = self.plane(x, y, aspect);
        self.zoom = (self.zoom * delta.exp()).clamp(0.35, 48.);
        self.center = point - (self.plane(x, y, aspect) - self.center);
    }
    fn rotate(&mut self, x: f32, y: f32, roll: f32) {
        // Screen-space rotations pass through both poles without snapping.
        let (sx, cx) = x.sin_cos();
        let (sy, cy) = y.sin_cos();
        let (sr, cr) = roll.sin_cos();
        let right = self.right * cx + self.right.cross(self.up) * sx;
        let up = self.up * cy + right.cross(self.up) * sy;
        let toward = right.cross(up).unit();
        self.right = (right * cr - up * sr).unit();
        self.up = toward.cross(self.right).unit();
    }
    // Pick the nearest surface along an orthographic ray. This changes
    // the depth of the pivot too, so a chosen eye stays put on rotation.
    fn pick(&self, mesh: &Mesh, point: V, species: Species) -> V {
        let scale = species.scale();
        let p = point / scale;
        let dir = self.right.cross(self.up);
        let mut nearest = f32::NEG_INFINITY;
        for tri in mesh.indices.chunks_exact(3) {
            if mesh.vertices[tri[0] as usize].animal != species.animal() {
                continue;
            }
            let a = mesh.vertices[tri[0] as usize].p;
            let u = mesh.vertices[tri[1] as usize].p - a;
            let v = mesh.vertices[tri[2] as usize].p - a;
            let n = u.cross(v);
            let d = n.dot(dir);
            if d.abs() < 1e-14 {
                continue;
            }
            let q = (p - a).cross(dir);
            let s = q.dot(u) / d;
            let t = -q.dot(v) / d;
            if s >= 0. && t >= 0. && s + t <= 1. {
                nearest = nearest.max((a - p).dot(n) / d);
            }
        }
        if nearest.is_finite() {
            point + dir * (nearest * scale)
        } else {
            point
        }
    }
}

#[derive(Default)]
struct Viewer {
    camera: Camera,
    mesh: Mesh,
    poses: life::Poses,
    time: Option<f32>,
    playing: bool,
    feeding: bool,
    mount: Mount,
    species: Species,
    light: u32,
    ivory: bool,
}
const CROSSING_END: f32 = 16.;
const ALERT_END: f32 = 12.6;
const FEED_START: f32 = 25.35;
const FEED_END: f32 = 27.64;

type Subject = Viewer;
type Command = u32;
impl Viewer {
    const APP: &'static str = "specimen";
    const FLAGS: &[&str] = &["--ivory", "--backlight", "--pikaia", "--trilobite"];
    const EFFECTS: &str = "species,playing,animated,feeding,light,ivory,mount";
    fn write_effects(&self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        let mount = match self.mount {
            Mount::Flat => "flat",
            Mount::Crossing => "crossing",
            Mount::Alert => "alert",
        };
        writeln!(
            out,
            ",{:?},{},{},{},{},{},{mount}",
            self.species,
            u8::from(self.playing),
            u8::from(self.time.is_some()),
            u8::from(self.feeding),
            self.light,
            u8::from(self.ivory)
        )
    }
    fn valid_start(view: u32, _: Option<f64>) -> bool {
        (1..=7).contains(&view)
    }
    fn command(name: &str) -> Option<(u32, usize)> {
        Some(match name {
            "head" => (2, 0),
            "tail" => (3, 0),
            "light" => (7, 0),
            "paper" => (8, 0),
            "play" => (9, 0),
            "rotate" => (11, 3),
            "pan" => (12, 2),
            "zoom" => (13, 3),
            "step" => (15, 0),
            "feed" => (16, 0),
            "species" => (17, 1),
            "crossing" => (18, 0),
            "guard" => (19, 0),
            _ => return None,
        })
    }
    fn apply_inputs(&mut self, inputs: &[capture::Input], aspect: f32) {
        for &capture::Input(action, [x, y, z]) in inputs {
            // Same dispatch as the viewer. All pointers are valid for this call.
            unsafe {
                specimen_event(self, action, x, y, z, aspect);
            }
        }
    }
    fn trace(&mut self) -> capture::Trace<'_> {
        capture::Trace {
            mode: if self.playing { "play" } else { "still" },
            subject: format!("{:?}", self.species),
            poses: &self.poses,
            sampled: match (self.time, self.species) {
                (Some(_), Species::Anomalocaris) => 0..1,
                (Some(_), Species::Trilobite) => life::SWIMMERS..life::SWIMMERS + 1,
                _ => 0..0, // Static meshes and the standalone Pikaia have no world trajectory.
            },
            waves: abi::Waves {
                splashes: [[0.; 4]; abi::SPLASHES],
                trains: [[0.; 4]; abi::WAVE_COUNT],
                ring: [0.; 4],
            },
            tap: None,
            escaping: 0,
            tracks: &[],
        }
    }

    fn advance(&mut self, seconds: f32) {
        let t = self.time.get_or_insert(0.);
        *t += seconds;
        match self.mount {
            Mount::Crossing => *t %= CROSSING_END,
            Mount::Alert => *t %= ALERT_END,
            Mount::Flat => {}
        }
        if self.feeding && *t >= FEED_END {
            *t = FEED_START + (*t - FEED_END);
        }
    }

    fn frame(&mut self, dt: f32, aspect: f32) -> Frame {
        if self.playing {
            self.advance(dt.clamp(0., 0.08) * if self.feeding { 0.35 } else { 1. });
        }
        if let Some(t) = self.time
            && self.species == Species::Anomalocaris
        {
            life::Alarms::default().sample(&mut self.poses, t);
        } else if let Some(t) = self.time
            && self.species == Species::Trilobite
        {
            life::mounted(&mut self.poses, t, self.mount);
        }
        let cam = &self.camera;
        let h = cam.half_height(aspect);
        let toward = cam.right.cross(cam.up);
        let light = match self.light {
            0 => cam.right * (-0.58) + cam.up * 0.68 + toward * 0.62,
            1 => cam.right * 0.94 + cam.up * 0.36 + toward * 0.22,
            2 => toward + cam.up * 0.1,
            _ => -toward + cam.up * 0.52 + cam.right * 0.29,
        }
        .unit();
        let lr = cam.up.cross(light).unit();
        Frame {
            eye_time: four(cam.center, self.time.unwrap_or_default()),
            right_aspect: four(cam.right, h * aspect),
            up_tan: four(cam.up, h),
            forward: four(toward, self.time.is_some() as u8 as f32),
            light: four(light, 0.),
            light_right: four(lr, 0.),
            light_up: four(light.cross(lr), 0.),
            focus: [
                self.ivory as u8 as f32,
                self.species.scale(),
                self.species.animal(),
                (self.mount == Mount::Crossing) as u8 as f32,
            ],
        }
    }
}

// The native bridge calls these callbacks synchronously on the main thread.
#[cfg(windows)]
#[unsafe(no_mangle)]
unsafe extern "C" fn specimen_playing(state: *const Viewer) -> bool {
    unsafe { (*state).playing }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn specimen_species(state: *const Viewer) -> u32 {
    unsafe { (*state).species as u32 }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn specimen_ivory(state: *const Viewer) -> bool {
    unsafe { (*state).ivory }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn specimen_frame(
    state: *mut Viewer,
    dt: f32,
    aspect: f32,
    out: *mut abi::ModelDraw,
    capacity_bytes: usize,
) -> bool {
    if !dt.is_finite() || dt < 0. || !aspect.is_finite() || aspect <= 0. {
        return false;
    }
    // SAFETY: the viewer and native frame packet are disjoint and exclusive.
    unsafe {
        transfer::write(state, out, capacity_bytes, |viewer| {
            Some(transfer::model(viewer.frame(dt, aspect), &viewer.poses))
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn specimen_event(
    state: *mut Viewer,
    action: u32,
    x: f32,
    y: f32,
    z: f32,
    aspect: f32,
) -> bool {
    let viewer = unsafe { &mut *state };
    let cam = &mut viewer.camera;
    match action {
        1..=6 => cam.mount(action, viewer.species),
        7 => viewer.light = (viewer.light + 1) % 4,
        8 => viewer.ivory = !viewer.ivory,
        9 => {
            viewer.time.get_or_insert(0.);
            viewer.playing = !viewer.playing;
        }
        10 => {
            cam.mount(1, viewer.species);
            viewer.time = None;
            viewer.feeding = false;
            viewer.mount = Mount::Flat;
            viewer.playing = false;
            viewer.light = 0;
            viewer.ivory = false;
        }
        11 => cam.rotate(x, y, z),
        12 => cam.center = cam.plane(-x, -y, aspect),
        13 => cam.zoom_at(x, y, z, aspect),
        14 => {
            let p = cam.plane(x, y, aspect);
            cam.center = if viewer.time.is_none() {
                cam.pick(&viewer.mesh, p, viewer.species)
            } else {
                p
            };
            cam.zoom = (cam.zoom * 2.).min(48.);
        }
        17 => {
            viewer.species = match x as u32 {
                0 => Species::Anomalocaris,
                1 => Species::Pikaia,
                2 => Species::Trilobite,
                _ => return viewer.playing,
            };
            viewer.feeding = false;
            viewer.mount = Mount::Flat;
            viewer.playing = false;
            viewer.time = None;
            cam.mount(1, viewer.species);
        }
        16 => {
            viewer.species = Species::Anomalocaris;
            cam.preset(7);
            viewer.time = Some(FEED_START);
            viewer.playing = true;
            viewer.feeding = true;
            viewer.mount = Mount::Flat;
        }
        18 | 19 if viewer.species == Species::Trilobite => {
            let view = if action == 18 { 9 } else { 0 };
            cam.mount(view, viewer.species);
            viewer.mount = if view == 9 {
                Mount::Crossing
            } else {
                Mount::Alert
            };
            viewer.time = Some(0.);
            viewer.playing = true;
        }
        15 => {
            viewer.playing = false;
            viewer.advance(1. / 60.);
        }
        _ => {}
    }
    viewer.playing
}

unsafe extern "C" {
    fn specimen_run(
        state: *mut std::ffi::c_void,
        shader: *const c_char,
        vertices: *const Vertex,
        vertex_bytes: usize,
        indices: *const u32,
        ranges: *const abi::ShoreRanges,
        texture: *const abi::Png,
        png: *const c_char,
        recorder: *mut std::ffi::c_void,
    ) -> i32;
}
fn run() -> Option<i32> {
    let mut viewer = Viewer::default();
    let mut snapshot = None;
    #[cfg(not(windows))]
    let mut export_dir = None;
    let mut view = 1;
    let (args, mut recorder) = capture::arguments(std::env::args_os().skip(1).collect())
        .map_err(|e| eprintln!("{e}"))
        .ok()?;
    let mut args = args
        .into_iter()
        .map(|a| a.into_string().ok())
        .collect::<Option<Vec<_>>>()?
        .into_iter();
    if let Some(r) = &mut recorder {
        r.asset(
            "cuticle",
            include_bytes!("../../../assets/asase_cuticle.png"),
        );
        r.check_inputs().map_err(|e| eprintln!("{e}")).ok()?;
        view = r.tape.view;
        viewer.time = r.tape.time.map(|v| v as f32);
        snapshot = Some(r.directory.clone());
    }
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(not(windows))]
            "--export" if export_dir.is_none() => export_dir = Some(args.next()?),
            "--snapshot" => snapshot = Some(CString::new(args.next()?).ok()?),
            "--view" => {
                view = args
                    .next()?
                    .parse()
                    .ok()
                    .filter(|v| (0..=7).contains(v) || *v == 9)?
            }
            "--pikaia" if viewer.species == Species::Anomalocaris => {
                viewer.species = Species::Pikaia
            }
            "--trilobite" if viewer.species == Species::Anomalocaris => {
                viewer.species = Species::Trilobite
            }
            "--time" => {
                viewer.time = Some(
                    args.next()?
                        .parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v >= 0.)?,
                )
            }
            "--ivory" => viewer.ivory = true,
            "--backlight" => viewer.light = 3,
            _ => return None,
        }
    }
    if viewer.species != Species::Anomalocaris && view == 7 {
        return None;
    }
    if view == 9 || view == 0 {
        if viewer.species != Species::Trilobite {
            return None;
        }
        viewer.mount = if view == 9 {
            Mount::Crossing
        } else {
            Mount::Alert
        };
        viewer.playing = viewer.time.is_none();
        viewer.time.get_or_insert(0.);
    }
    viewer.camera.mount(view, viewer.species);
    let scene = match igarape::scene::specimen() {
        Ok(scene) => scene,
        Err(e) => {
            eprintln!("{e}");
            return Some(1);
        }
    };
    viewer.mesh = scene.mesh;
    #[cfg(not(windows))]
    if let Some(dir) = export_dir {
        if viewer.species != Species::Anomalocaris || snapshot.is_some() {
            return None;
        }
        if let Err(e) = export::write(&mut viewer, std::path::Path::new(&dir)) {
            eprintln!("specimen export failed: {e}");
            return Some(1);
        }
        snapshot = Some(CString::new(format!("{dir}/metal.png")).ok()?);
    }
    // The Windows demo opens in motion. Explicit poses and replays stay deterministic.
    #[cfg(windows)]
    if snapshot.is_none() && viewer.time.is_none() && viewer.species == Species::Anomalocaris {
        viewer.time = Some(3.6);
        viewer.playing = true;
    }
    let shader = CString::new(SHADER).unwrap();
    // The bridge copies both buffers before any callbacks, and releases
    // the window and stops drawing before returning to Rust.
    let result = unsafe {
        specimen_run(
            (&raw mut viewer).cast(),
            shader.as_ptr(),
            viewer.mesh.vertices.as_ptr(),
            size_of_val(viewer.mesh.vertices.as_slice()),
            viewer.mesh.indices.as_ptr(),
            &scene.ranges,
            &CUTICLE,
            snapshot.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            capture::context(&mut recorder),
        )
    };
    if result == 0
        && let Some(mut r) = recorder
    {
        r.finish().map_err(|e| eprintln!("{e}")).ok()?;
    }
    Some(result)
}
fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--check-shaders"]) {
        unsafe extern "C" {
            fn specimen_check_shaders(source: *const c_char) -> i32;
        }
        let source = CString::new(SHADER).unwrap();
        // SAFETY: the native check borrows the terminated source only during this call.
        return if unsafe { specimen_check_shaders(source.as_ptr()) } == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    #[cfg(not(windows))]
    if let Some(mode @ ("--landmarks" | "--check-landmarks")) = std::env::args().nth(1).as_deref() {
        return landmarks::run(mode == "--check-landmarks");
    }
    match run() {
        Some(0) => ExitCode::SUCCESS,
        Some(_) => ExitCode::FAILURE,
        None => {
            eprintln!(
                "specimen [--snapshot FILE.png | --export NEW_DIR] [--view 0..7|9] [--pikaia | --trilobite] [--time SECONDS] [--ivory] [--backlight]"
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(windows))]
    fn inspection_shader_only_builds_the_exhibit_passes() {
        let stages: Vec<_> = SHADER
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace();
                match words.next()? {
                    "vertex" | "fragment" | "kernel" => words.nth(1)?.split('(').next(),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(
            stages,
            [
                "fullScreen",
                "specimenBackdrop",
                "specimenShadow",
                "specimenVertex",
                "specimenFragment"
            ]
        );
        assert!(!SHADER.contains("shoreWind"));
    }

    #[test]
    fn window_paper_matches_the_metal_backdrop_from_launch_through_reset() {
        fn check(viewer: &mut Viewer, ivory: bool) {
            assert_eq!(unsafe { specimen_ivory(viewer) }, ivory);
            assert_eq!(viewer.frame(0., 1.6).focus[0], f32::from(ivory));
        }

        for ivory in [false, true] {
            let mut viewer = Viewer {
                ivory,
                ..Default::default()
            };
            check(&mut viewer, ivory);
            for (action, x, expected) in [
                (8, 0., !ivory), // Toggle twice, then change specimens.
                (8, 0., ivory),
                (17, 1., ivory),
                (17, 2., ivory),
                (16, 0., ivory), // Feeding switches back to Anomalocaris.
                (10, 0., false), // Reset restores the dark background.
                (8, 0., true),
            ] {
                unsafe { specimen_event(&mut viewer, action, x, 0., 0., 1.6) };
                check(&mut viewer, expected);
            }
        }
    }

    #[test]
    fn specimen_transfer_rejects_short_storage_and_keeps_the_previous_pose() {
        let mut viewer = Viewer {
            playing: true,
            time: Some(1.),
            ..Default::default()
        };
        transfer::rejects_invalid_output(|ptr, n| unsafe {
            specimen_frame(&mut viewer, 0.05, 1.6, ptr, n)
        });
        assert_eq!(viewer.time, Some(1.));
        let mut out = std::mem::MaybeUninit::uninit();
        let bytes = size_of::<abi::ModelDraw>();
        assert!(unsafe { specimen_frame(&mut viewer, 0.05, 1.6, out.as_mut_ptr(), bytes) });
        let first = unsafe { out.assume_init() };
        let poses: Vec<_> = viewer.poses.palette().collect();
        assert_eq!(first.frame.eye_time[3], 1.05);
        assert_eq!(
            unsafe { specimen_species(&viewer) },
            Species::Anomalocaris as u32
        );
        let mut next = std::mem::MaybeUninit::uninit();
        assert!(unsafe { specimen_frame(&mut viewer, 0.05, 1.6, next.as_mut_ptr(), bytes) });
        assert!(!viewer.poses.palette().eq(poses.iter().copied()));
        assert!(first.poses.as_slice() == poses);
    }

    #[test]
    fn replay_controls_the_mount_and_pose() {
        for (src, species) in [
            (
                include_str!("../../../scenes/shore/head.scene"),
                Species::Anomalocaris,
            ),
            (
                include_str!("../../../scenes/shore/crossing.scene"),
                Species::Trilobite,
            ),
        ] {
            let tape = capture::Tape::parse(src).unwrap();
            let mut viewer = Viewer::default();
            viewer.camera.mount(tape.view, viewer.species);
            for i in 0..60 {
                tape.apply(i, &mut viewer, 1.6);
                viewer.frame(if i == 0 { 0. } else { 1. / 60. }, 1.6);
            }
            assert_eq!(viewer.species, species);
            assert!(viewer.playing && viewer.time.unwrap() > 0.);
            if species == Species::Trilobite {
                assert!(matches!(viewer.mount, Mount::Crossing));
            }
        }
    }

    #[test]
    fn backlight_follows_the_camera_and_cycles_to_default() {
        for preset in 1..=6 {
            let mut viewer = Viewer::default();
            viewer.camera.preset(preset);
            let initial = viewer.frame(0., 1.6);
            for i in 1..=4 {
                unsafe { specimen_event(&mut viewer, 7, 0., 0., 0., 1.6) };
                let f = viewer.frame(0., 1.6);
                let direction: f32 = (0..3).map(|k| f.light[k] * f.forward[k]).sum();
                assert_eq!(direction < 0., i == 3);
                assert!(f.light_right.iter().all(|x| x.is_finite()));
            }
            assert_eq!(initial, viewer.frame(0., 1.6));
        }
    }

    #[test]
    fn pan_tracks_drag_and_step_holds_the_pose_until_reset() {
        let mut viewer = Viewer::default();
        let initial = viewer.frame(0., 1.6);
        let p = viewer.camera.center;
        unsafe {
            specimen_event(&mut viewer, 13, 0., 0., 1.5, 1.6);
            specimen_event(&mut viewer, 12, 0.4, -0.2, 0., 1.6);
            assert!((viewer.camera.plane(0.4, -0.2, 1.6) - p).len() < 1e-6);
            assert!(specimen_event(&mut viewer, 9, 0., 0., 0., 1.6));
            let playing = viewer.frame(0.02, 1.6);
            assert!(!specimen_event(&mut viewer, 15, 0., 0., 0., 1.6));
            let stepped = viewer.frame(0.02, 1.6);
            assert!((stepped.eye_time[3] - playing.eye_time[3] - 1. / 60.).abs() < 1e-6);
            assert_eq!(viewer.frame(1., 1.6), stepped);
            specimen_event(&mut viewer, 10, 0., 0., 0., 1.6);
            assert_eq!(viewer.frame(1., 1.6), initial);
        }
    }

    #[test]
    fn feeding_replays_slowly_and_can_step_through_the_loop() {
        let mut viewer = Viewer::default();
        let event = |v: &mut Viewer, action| unsafe { specimen_event(v, action, 0., 0., 0., 1.6) };
        assert!(event(&mut viewer, 16));
        viewer.frame(0.04, 1.6);
        assert!((viewer.time.unwrap() - FEED_START - 0.014).abs() < 1e-5);
        viewer.time = Some(FEED_END - 0.01);
        assert!(!event(&mut viewer, 15));
        let t = viewer.time.unwrap();
        assert!((FEED_START..FEED_START + 0.01).contains(&t));
        viewer.frame(0.05, 1.6);
        assert_eq!(viewer.time, Some(t));
        event(&mut viewer, 10);
        assert!(!viewer.feeding && viewer.time.is_none());
    }

    #[test]
    fn pikaia_can_be_inspected_played_and_switched_back_to_feeding() {
        let mut viewer = Viewer::default();
        life::specimen(&mut viewer.mesh);
        let action = |v: &mut Viewer, key| unsafe { specimen_event(v, key, 0., 0., 0., 1.6) };
        action(&mut viewer, 16);
        assert!(!unsafe { specimen_event(&mut viewer, 17, 1., 0., 0., 1.6) });
        assert!(viewer.species == Species::Pikaia && !viewer.feeding && viewer.time.is_none());
        action(&mut viewer, 5);
        let point = viewer
            .camera
            .pick(&viewer.mesh, V::default(), Species::Pikaia);
        assert!(point.2 < -0.006 && point.2 > -0.014);
        assert!(action(&mut viewer, 9));
        let f = viewer.frame(0.02, 1.6);
        assert_eq!((f.focus[1], f.eye_time[3]), (Species::Pikaia.scale(), 0.02));
        assert!(!action(&mut viewer, 10));
        assert!(viewer.species == Species::Pikaia && viewer.time.is_none());
        assert!(action(&mut viewer, 16));
        assert!(viewer.feeding && viewer.species == Species::Anomalocaris);
        assert_eq!(viewer.frame(0., 1.6).focus[2], 0.);
    }

    #[test]
    fn trilobite_picking_and_stationary_walk_use_the_first_crawler() {
        let mut viewer = Viewer::default();
        life::specimen(&mut viewer.mesh);
        let action = |v: &mut Viewer, key| unsafe { specimen_event(v, key, 0., 0., 0., 1.6) };
        action(&mut viewer, 16);
        assert!(!unsafe { specimen_event(&mut viewer, 17, 2., 0., 0., 1.6) });
        assert_eq!(unsafe { specimen_species(&viewer) }, 2);
        assert!(!viewer.feeding && viewer.time.is_none());
        let species = Species::Trilobite;
        for id in [1, 4, 5, 6] {
            action(&mut viewer, id);
            let cam = &viewer.camera;
            let h = cam.half_height(1.6);
            for v in viewer
                .mesh
                .vertices
                .iter()
                .filter(|v| v.animal == species.animal())
            {
                let d = v.p * species.scale() - cam.center;
                assert!(d.dot(cam.right).abs() < h * 1.6 && d.dot(cam.up).abs() < h);
            }
        }
        action(&mut viewer, 4);
        action(&mut viewer, 14);
        let height = viewer.camera.center.1 / species.scale();
        assert!((0.012..0.018).contains(&height));
        action(&mut viewer, 9);
        let f = viewer.frame(0.05, 1.6);
        let mut poses = life::Poses::default();
        life::Alarms::default().sample(&mut poses, 0.05);
        assert_eq!(f.focus[2], species.animal());
        let phase = viewer.poses.crawlers[0].stride;
        assert_eq!(phase, poses.crawlers[0].stride);
        assert!(!action(&mut viewer, 15));
        viewer.frame(0., 1.6);
        assert!(viewer.poses.crawlers[0].stride > phase);
        action(&mut viewer, 10);
        assert_eq!(viewer.species, species);
        assert_eq!(viewer.frame(0., 1.6).forward[3], 0.);
        assert!(action(&mut viewer, 16));
        assert_eq!(viewer.species, Species::Anomalocaris);
    }

    #[test]
    fn anchored_zoom_and_free_rotation() {
        let mut c = Camera::default();
        for i in 0..10000 {
            c.rotate(0.017, -0.021, 0.009);
            let p = c.plane(0.6, -0.41, 1.5);
            c.zoom_at(0.6, -0.41, if i % 2 == 0 { 0.05 } else { -0.05 }, 1.5);
            assert!((p - c.plane(0.6, -0.41, 1.5)).len() < 1e-6);
            assert!((c.right.cross(c.up).len() - 1.).abs() < 1e-5);
            assert!(c.right.dot(c.up).abs() < 1e-5);
        }
    }
    #[test]
    fn crossing_mount_can_pause_loop_and_return_to_flat_ground() {
        let mut v = Viewer::default();
        let event = |v: &mut Viewer, key| unsafe { specimen_event(v, key, 0., 0., 0., 1.6) };
        assert!(!event(&mut v, 18));
        unsafe { specimen_event(&mut v, 17, 2., 0., 0., 1.6) };
        assert!(event(&mut v, 18));
        v.advance(9.5);
        assert!(!event(&mut v, 9));
        assert_eq!(v.frame(0.1, 1.6).focus[3], 1.);
        assert_eq!(v.time, Some(9.5));
        assert!(v.poses.plates.frames[0][0][1] < -0.1);
        v.advance(CROSSING_END - 9.5);
        assert_eq!(v.time, Some(0.));
        event(&mut v, 10);
        event(&mut v, 9);
        assert_eq!(v.frame(0.1, 1.6).focus[3], 0.);
        for frame in v.poses.plates.frames[0] {
            assert_eq!(frame, [1., 0., 0., 0.]);
        }
    }

    #[test]
    fn alert_mount_replays_at_the_same_phase_after_a_pause() {
        let mut v = Viewer::default();
        let event = |v: &mut Viewer, key| unsafe { specimen_event(v, key, 0., 0., 0., 1.6) };
        assert!(!event(&mut v, 19));
        unsafe { specimen_event(&mut v, 17, 2., 0., 0., 1.6) };
        assert!(event(&mut v, 19));
        v.advance(4.75);
        assert!(!event(&mut v, 9));
        assert_eq!(v.frame(0.02, 1.6).focus[3], 0.);
        assert_eq!(v.poses.crawlers[0].curl, 1.);
        let held = v.poses.plates.probes[0];
        event(&mut v, 15);
        assert!(v.time.unwrap() > 4.75);
        event(&mut v, 19);
        v.advance(4.75);
        v.frame(0., 1.6);
        assert_eq!(v.poses.plates.probes[0], held);
        v.advance(ALERT_END - 4.75);
        assert_eq!(v.time, Some(0.));
        event(&mut v, 18);
        assert_eq!(v.frame(0., 1.6).focus[3], 1.);
        assert_eq!(v.poses.crawlers[0].curl, 0.);
    }

    #[test]
    fn mounted_animals_and_surface_pivot() {
        use igarape::scene::Material as Mat;
        let scene = igarape::scene::specimen().unwrap();
        let mesh = scene.mesh;
        let opaque = scene.ranges.translucent_start;
        assert!(opaque > 0 && opaque < mesh.indices.len());
        assert!(
            mesh.vertices
                .iter()
                .all(|v| if v.material == Mat::Pikaia.raw() {
                    v.animal == life::PREY_SLOT as f32 && v.motion == 0.
                } else if v.material == Mat::Stone.raw() {
                    v.animal < 0.
                } else if v.animal == Species::Trilobite.animal() {
                    matches!(
                        Mat::decode(v.material),
                        Some(Mat::Eye | Mat::Trilobite | Mat::TrilobiteLimb)
                    )
                } else {
                    v.animal == 0.
                })
        );
        let mut c = Camera::default();
        c.preset(4);
        let p = c.pick(&mesh, c.center, Species::Anomalocaris);
        assert!(p.1 > 0. && p.1 < 0.06);
        assert!((c.pick(&mesh, p + V::UP * 0.15, Species::Anomalocaris) - p).len() < 1e-6);
    }
}
