mod fish;
mod food;
mod habitat;
mod math;
mod mesh;
mod shrimp;

use fish::{Shoal, Species};
use math::V;
use mesh::{Mesh, Pose, Vertex};
use std::ffi::{CString, c_char, c_int, c_void};
use std::process::ExitCode;

#[repr(C)]
#[derive(Default)]
struct Frame {
    eye_time: [f32; 4],
    right_aspect: [f32; 4],
    up_tan: [f32; 4],
    forward: [f32; 4],
    light: [f32; 4],
    light_right: [f32; 4],
    light_up: [f32; 4],
    focus: [f32; 4],
    legs: shrimp::LegRig,
}
fn vec4(v: V, w: f32) -> [f32; 4] {
    [v.0, v.1, v.2, w]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Tank,
    Shrimp,
    Fish(Species),
}

#[repr(C)]
#[derive(Default)]
struct FishSelection {
    species: u32,
    number: u32,
    count: u32,
}

struct State {
    shoal: Shoal,
    poses: Vec<Pose>,
    view: View,
    individuals: [usize; 3],
    follow_heading: Option<f32>,
    time: f64,
    yaw: f32,
    elevation: f32,
    distance: f32,
}
impl State {
    fn reset(&mut self) {
        self.view = View::Tank;
        self.yaw = 0.;
        self.elevation = 0.075;
        self.distance = 8.65;
    }
    fn focus_shrimp(&mut self) {
        self.view = View::Shrimp;
        self.follow_heading = None;
        self.yaw = 0.;
        self.elevation = 0.26;
        self.distance = 1.48;
    }
    fn focus_fish(&mut self, kind: Species) {
        if !matches!(self.view, View::Fish(_)) {
            self.yaw = 0.26;
            self.elevation = 0.11;
            self.distance = 1.45;
        }
        self.view = View::Fish(kind);
        self.follow_heading = None;
    }

    fn step_fish(&mut self, next: bool) {
        if let View::Fish(kind) = self.view {
            let count = self.shoal.group(kind).len();
            let number = &mut self.individuals[kind as usize];
            *number = (*number + if next { 1 } else { count - 1 }) % count;
            self.follow_heading = None;
        }
    }

    fn selection(&self) -> FishSelection {
        if let View::Fish(kind) = self.view {
            FishSelection {
                species: kind as u32 + 1,
                number: self.individuals[kind as usize] as u32 + 1,
                count: self.shoal.group(kind).len() as u32,
            }
        } else {
            FishSelection::default()
        }
    }

    fn frame(&mut self, dt: f64, aspect: f32) -> Frame {
        self.time += dt;
        let t = self.time as f32;
        let first_shrimp = self.poses.len() - shrimp::COUNT - food::SLOTS;
        let (fish, shrimp) = self.poses.split_at_mut(first_shrimp);
        self.shoal.update(self.time, fish);
        let (shrimp, grains) = shrimp.split_at_mut(shrimp::COUNT);
        let (legs, shrimp_track) = self.shoal.sample_floor(self.time, shrimp, grains);
        let (look, yaw, distance, focus_margin) = match self.view {
            View::Tank => (V(0., 1.80, -0.18), self.yaw, self.distance, 0.),
            View::Shrimp => {
                let heading = shrimp[0].attitude[0];
                // Watch from the open sand in front of the plants, including when
                // a retreat turns the animal towards the back of the aquarium.
                let oblique = 0.54 * heading.cos();
                let follow = self.follow_heading.get_or_insert(oblique);
                *follow += (oblique - *follow) * (-(-3. * dt as f32).exp_m1());
                // Ease the closest part of the zoom toward the ventral food basin.
                let close = ((0.74 - self.distance) / 0.30).clamp(0., 1.);
                let close = close * close * (3. - 2. * close);
                let reach = 0.15 + 0.13 * close;
                let target = shrimp_track
                    + V(
                        reach * heading.cos(),
                        -0.033 - 0.036 * close,
                        reach * heading.sin(),
                    ) * shrimp[0].center[3];
                (
                    target,
                    self.yaw + *follow,
                    self.distance,
                    0.32 * shrimp[0].center[3],
                )
            }
            View::Fish(kind) => {
                let id = self.shoal.group(kind).start + self.individuals[kind as usize];
                let pose = fish[id];
                let [x, y, z, scale] = pose.center;
                let [heading, pitch, ..] = pose.attitude;
                let forward = V(
                    heading.cos() * pitch.cos(),
                    pitch.sin(),
                    heading.sin() * pitch.cos(),
                );
                let cheek = V(x, y, z) + forward * (0.22 * scale) + V::UP * (0.025 * scale);
                // Keep the horizon level and ease around a turning fish, taking
                // the short arc across the -pi/pi boundary.
                let follow = self.follow_heading.get_or_insert(heading);
                let delta = heading - *follow;
                *follow += delta.sin().atan2(delta.cos()) * (-(-4. * dt as f32).exp_m1());
                (
                    cheek,
                    self.yaw - *follow,
                    self.distance * scale,
                    0.40 * scale,
                )
            }
        };
        let (s, c) = yaw.sin_cos();
        let (e, k) = self.elevation.sin_cos();
        let back = V(s * k, e, c * k);
        let eye = look + back * distance;
        let right = V(c, 0., -s);
        let up = back.cross(right);
        let light = V(-0.42, 0.89, 0.29).unit();
        let lr = V::UP.cross(light).unit();
        // The focus band follows the same individual as the camera. Its far
        // edge includes the fish's gill cover or the shrimp's feeding brushes.
        let zoom = ((2.7 - self.distance) / 2.0).clamp(0., 1.);
        let aperture = 0.007 * zoom * zoom * (3. - 2. * zoom);
        Frame {
            focus: [distance + focus_margin, aperture, 0., 0.],
            legs,
            eye_time: vec4(eye, t),
            right_aspect: vec4(right, aspect),
            up_tan: vec4(up, 0.294),
            forward: vec4(-back, 0.),
            light: vec4(light, 0.),
            light_right: vec4(lr, 0.),
            light_up: vec4(light.cross(lr), 0.),
        }
    }
}
#[repr(C)]
struct Scene {
    state: *mut c_void,
    vertices: *const Vertex,
    vertex_bytes: usize,
    indices: *const u32,
    index_count: usize,
    shell_start: usize,
    translucent_start: usize,
    pose_bytes: usize,
    shader: *const c_char,
    pigment: *const u8,
    pigment_width: usize,
    pigment_height: usize,
    pigment_layers: usize,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_frame(
    state: *mut State,
    dt: f64,
    aspect: f32,
    out: *mut Frame,
) -> *const Pose {
    // The native view invokes these callbacks serially on the main thread.
    unsafe {
        let state = &mut *state;
        out.write(state.frame(dt, aspect));
        state.poses.as_ptr()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_camera(state: *mut State, dx: f32, dy: f32, zoom: f32, reset: bool) {
    let s = unsafe { &mut *state };
    if reset {
        s.reset();
        return;
    }
    let yaw = s.yaw - dx * 0.0035;
    s.yaw = if !matches!(s.view, View::Tank) {
        yaw.sin().atan2(yaw.cos())
    } else {
        yaw.clamp(-0.69, 0.69)
    };
    let (min_elevation, max_elevation, near, far) = match s.view {
        View::Tank => (-0.07, 0.32, 5.6, 10.1),
        View::Shrimp => (0.07, 1.50, 0.44, 4.2),
        View::Fish(_) => (-0.67, 1.0, 0.68, 4.2),
    };
    s.elevation = (s.elevation + dy * 0.0027).clamp(min_elevation, max_elevation);
    s.distance = (s.distance * (zoom * 0.018).exp()).clamp(near, far);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_food_count(state: *const State) -> u32 {
    unsafe { (*state).shoal.food.count as u32 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_feed(state: *mut State) -> u32 {
    unsafe { (*state).shoal.food.scatter() as u32 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_feed_shrimp(state: *mut State) -> bool {
    let state = unsafe { &mut *state };
    if state.view != View::Shrimp {
        state.focus_shrimp();
    }
    state.shoal.feed_shrimp()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_focus_shrimp(state: *mut State) {
    unsafe {
        (*state).focus_shrimp();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_focus_fish(state: *mut State, key: u32) {
    if let Some(kind) = Species::from_key(key) {
        unsafe {
            (*state).focus_fish(kind);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_step_fish(state: *mut State, next: bool) {
    unsafe {
        (*state).step_fish(next);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_fish_selection(state: *const State) -> FishSelection {
    unsafe { (*state).selection() }
}
unsafe extern "C" {
    fn aquarium_run(scene: *const Scene, snapshot: *const c_char, smoke: bool, ssao: bool)
    -> c_int;
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mut snapshot = None;
    let mut time = 0.;
    let mut smoke = false;
    let mut ssao = true;
    let mut initial_view = View::Tank;
    while let Some(arg) = args.next() {
        match arg.to_str() {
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
            Some("--ssao") => ssao = true,
            Some("--no-ssao") => ssao = false,
            Some("--smoke-test") => smoke = true,
            Some(s) if s.starts_with("-psn_") => {}
            _ => return usage(),
        }
    }
    let mut mesh = Mesh::default();
    habitat::build(&mut mesh);
    let mut shoal = Shoal::new(&mut mesh);
    let mut poses = shoal.poses(time);
    shrimp::build(&mut mesh, poses.len());
    food::build(&mut mesh, poses.len() + shrimp::COUNT);
    let shell_start = mesh.indices.len();
    shrimp::build_shells(&mut mesh, poses.len());
    let translucent_start = mesh.indices.len();
    shrimp::build_appendages(&mut mesh, poses.len());
    shrimp::build_pleopods(&mut mesh, poses.len());
    poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
    let mut state = State {
        shoal,
        view: View::Tank,
        individuals: [0; 3],
        follow_heading: None,
        poses,
        time,
        yaw: 0.,
        elevation: 0.,
        distance: 0.,
    };
    state.reset();
    match initial_view {
        View::Tank => (),
        View::Shrimp => state.focus_shrimp(),
        View::Fish(k) => state.focus_fish(k),
    }
    let shader = CString::new(include_str!("../assets/water.metal")).unwrap();
    let pigment = shrimp::pigment::generate();
    let scene = Scene {
        vertices: mesh.vertices.as_ptr(),
        vertex_bytes: std::mem::size_of_val(&mesh.vertices[..]),
        indices: mesh.indices.as_ptr(),
        index_count: mesh.indices.len(),
        shell_start,
        translucent_start,
        pose_bytes: std::mem::size_of_val(&state.poses[..]),
        shader: shader.as_ptr(),
        pigment: pigment.as_ptr().cast(),
        pigment_width: shrimp::pigment::WIDTH,
        pigment_height: shrimp::pigment::HEIGHT,
        pigment_layers: shrimp::COUNT,
        state: (&raw mut state).cast(),
    };
    let code = unsafe {
        aquarium_run(
            &scene,
            snapshot.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            smoke,
            ssao,
        )
    };
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
fn usage() -> ExitCode {
    eprintln!(
        "igarape [--ssao | --no-ssao] [--snapshot image.png] [--time seconds] [--shrimp-view | --fish-view 1|2|3]"
    );
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fish_camera_tracks_each_individual_and_wraps_within_its_species() {
        let mut shoal = Shoal::new(&mut Mesh::default());
        let mut poses = shoal.poses(0.);
        poses.resize(poses.len() + shrimp::COUNT + food::SLOTS, Pose::default());
        let mut state = State {
            shoal,
            poses,
            view: View::Tank,
            individuals: [0; 3],
            time: 0.,
            yaw: 0.,
            elevation: 0.,
            distance: 0.,
            follow_heading: None,
        };
        state.reset();
        assert_eq!(state.frame(0., 1.6).focus[1], 0.);
        for kind in [Species::Cardinal, Species::Rummy, Species::Angel] {
            state.focus_fish(kind);
            let group = state.shoal.group(kind);
            state.step_fish(false);
            assert_eq!(state.selection().number, group.len() as u32);
            state.step_fish(true);
            for (i, id) in group.clone().enumerate() {
                assert_eq!(state.selection().number, i as u32 + 1);
                // The final, separated position must be the camera's target
                // both in motion and on a repeated draw during pause.
                for dt in [0.13, 0.] {
                    let f = state.frame(dt, 1.6);
                    let [x, y, z, scale] = state.poses[id].center;
                    let [yaw, pitch, ..] = state.poses[id].attitude;
                    let cheek = V(x, y, z)
                        + V(
                            yaw.cos() * pitch.cos(),
                            pitch.sin(),
                            yaw.sin() * pitch.cos(),
                        ) * (0.22 * scale)
                        + V::UP * (0.025 * scale);
                    let [ex, ey, ez, _] = f.eye_time;
                    let [fx, fy, fz, _] = f.forward;
                    assert!(f.focus[0] > state.distance * scale && f.focus[1] > 0.);
                    assert!(
                        (V(ex, ey, ez) + V(fx, fy, fz) * (state.distance * scale) - cheek).len()
                            < 1e-4
                    );
                }
                state.step_fish(true);
            }
            assert_eq!(state.selection().number, 1);
            state.step_fish(true);
        }
        state.focus_shrimp();
        let default_focus = state.frame(0., 1.6).focus;
        state.distance = 0.44;
        let close_focus = state.frame(0., 1.6).focus;
        assert!(close_focus[0] < default_focus[0] && close_focus[1] > default_focus[1]);
        assert_eq!(state.selection().count, 0);
        state.focus_fish(Species::Cardinal);
        assert_eq!(state.selection().number, 2);
        state.reset();
        assert_eq!(state.selection().count, 0);
    }
    #[test]
    fn generated_scene_matches_metal_layout_and_bounds() {
        assert_eq!(size_of::<Vertex>(), 64);
        assert_eq!(size_of::<Pose>(), 48);
        assert_eq!(size_of::<Frame>(), 128 + 24 * 4 * 16 + 4 * 2 * 16);
        assert!(size_of::<Frame>() <= 4096);
        let mut mesh = Mesh::default();
        habitat::build(&mut mesh);
        let mut shoal = Shoal::new(&mut mesh);
        let fish_count = shoal.poses(0.).len();
        shrimp::build(&mut mesh, fish_count);
        food::build(&mut mesh, fish_count + shrimp::COUNT);
        let shell_start = mesh.indices.len();
        shrimp::build_shells(&mut mesh, fish_count);
        let translucent_start = mesh.indices.len();
        shrimp::build_appendages(&mut mesh, fish_count);
        shrimp::build_pleopods(&mut mesh, fish_count);
        // Held morsels occlude the claws. Only translucent limb and mouthpart materials
        // belong to the read-only depth pass.
        for (index, &vertex) in mesh.indices.iter().enumerate() {
            let material = mesh.vertices[vertex as usize].material;
            assert_eq!(
                material == 13.
                    || material == shrimp::EYESTALK as f32
                    || material == shrimp::ANTENNAL_SCALE as f32,
                (shell_start..translucent_start).contains(&index)
            );
            assert_eq!(
                (15.0..=18.0).contains(&material) || material == shrimp::MOUTH_CUTICLE as f32,
                index >= translucent_start
            );
        }
        // Both Metal passes bind the pose array with setVertexBytes.
        assert!((fish_count + shrimp::COUNT + food::SLOTS) * size_of::<Pose>() <= 4096);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        assert!(mesh.vertices.iter().all(|v| v.p.len().is_finite()
            && v.n.len().is_finite()
            && v.animal < (fish_count + shrimp::COUNT + food::SLOTS) as f32));
        for t in [0., 20., 125., 3200.] {
            assert!(
                shoal.poses(t).iter().all(|p| p
                    .center
                    .into_iter()
                    .chain(p.attitude)
                    .all(f32::is_finite))
            );
        }
    }
}
