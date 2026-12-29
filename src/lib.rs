//! Rust geometry and simulation shared by 浅瀬 and 標本室.
//! Keep native entry points, embedded images and shaders in the applications.
#![forbid(unsafe_code)]

pub mod abi;
pub mod life;
pub mod math;
pub mod mesh;
pub mod scene;
pub mod street;
pub mod tracking;

use abi::{Pose, Vertex};
use math::V;
use mesh::Mesh;

pub fn four(p: V, w: f32) -> [f32; 4] {
    [p.0, p.1, p.2, w]
}
