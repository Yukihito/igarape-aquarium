mod fish;
mod habitat;
mod math;
mod mesh;
mod shrimp;

use fish::Shoal;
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
}
fn vec4(v: V, w: f32) -> [f32; 4] {
    [v.0, v.1, v.2, w]
}
struct State {
    shoal: Shoal,
    poses: Vec<Pose>,
    shrimp_view: bool,
    time: f64,
    yaw: f32,
    elevation: f32,
    distance: f32,
}
impl State {
    fn reset(&mut self) {
        self.shrimp_view = false;
        self.yaw = 0.;
        self.elevation = 0.075;
        self.distance = 8.65;
    }
    fn focus_shrimp(&mut self) {
        self.shrimp_view = true;
        self.yaw = 0.09;
        self.elevation = 0.26;
        self.distance = 2.05;
    }
    fn frame(&mut self, dt: f64, aspect: f32) -> Frame {
        self.time += dt;
        let t = self.time as f32;
        let first_shrimp = self.poses.len() - shrimp::COUNT;
        let (fish, shrimp) = self.poses.split_at_mut(first_shrimp);
        self.shoal.update(t, fish);
        shrimp::update(t, shrimp);
        let look = if self.shrimp_view {
            let [x, y, z, scale] = shrimp[0].center;
            V(x, y + 0.21 * scale, z)
        } else {
            V(0., 1.80, -0.18)
        };
        let (s, c) = self.yaw.sin_cos();
        let (e, k) = self.elevation.sin_cos();
        let back = V(s * k, e, c * k);
        let eye = look + back * self.distance;
        let right = V(c, 0., -s);
        let up = back.cross(right);
        let light = V(-0.42, 0.89, 0.29).unit();
        let lr = V::UP.cross(light).unit();
        Frame {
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
    pose_count: usize,
    shader: *const c_char,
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
    s.yaw = (s.yaw - dx * 0.0035).clamp(-0.69, 0.69);
    let (min_elevation, max_elevation, near, far) = if s.shrimp_view {
        (0.10, 0.84, 1.24, 4.2)
    } else {
        (-0.07, 0.32, 5.6, 10.1)
    };
    s.elevation = (s.elevation + dy * 0.0027).clamp(min_elevation, max_elevation);
    s.distance = (s.distance * (zoom * 0.018).exp()).clamp(near, far);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn aqua_focus_shrimp(state: *mut State) {
    unsafe {
        (*state).focus_shrimp();
    }
}
unsafe extern "C" {
    fn aquarium_run(scene: *const Scene, snapshot: *const c_char, smoke: bool) -> c_int;
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mut snapshot = None;
    let mut time = 0.;
    let mut smoke = false;
    let mut shrimp_view = false;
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
            Some("--shrimp-view") => shrimp_view = true,
            Some("--smoke-test") => smoke = true,
            Some(s) if s.starts_with("-psn_") => {}
            _ => return usage(),
        }
    }
    let mut mesh = Mesh::default();
    habitat::build(&mut mesh);
    let shoal = Shoal::new(&mut mesh);
    let mut poses = shoal.poses(time as f32);
    shrimp::build(&mut mesh, poses.len());
    poses.resize(poses.len() + shrimp::COUNT, Pose::default());
    let mut state = State {
        shoal,
        shrimp_view,
        poses,
        time,
        yaw: 0.,
        elevation: 0.,
        distance: 0.,
    };
    state.reset();
    if shrimp_view {
        state.focus_shrimp();
    }
    let shader = CString::new(include_str!("../assets/water.metal")).unwrap();
    let scene = Scene {
        vertices: mesh.vertices.as_ptr(),
        vertex_bytes: std::mem::size_of_val(&mesh.vertices[..]),
        indices: mesh.indices.as_ptr(),
        index_count: mesh.indices.len(),
        pose_count: state.poses.len(),
        shader: shader.as_ptr(),
        state: (&raw mut state).cast(),
    };
    let code = unsafe {
        aquarium_run(
            &scene,
            snapshot.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            smoke,
        )
    };
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
fn usage() -> ExitCode {
    eprintln!("igarape [--snapshot image.png] [--time seconds] [--shrimp-view]");
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_scene_matches_metal_layout_and_bounds() {
        assert_eq!(size_of::<Vertex>(), 56);
        assert_eq!(size_of::<Pose>(), 32);
        assert_eq!(size_of::<Frame>(), 112);
        let mut mesh = Mesh::default();
        habitat::build(&mut mesh);
        let shoal = Shoal::new(&mut mesh);
        let fish_count = shoal.poses(0.).len();
        shrimp::build(&mut mesh, fish_count);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        assert!(mesh.vertices.iter().all(|v| v.p.len().is_finite()
            && v.n.len().is_finite()
            && v.animal < (fish_count + shrimp::COUNT) as f32));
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
