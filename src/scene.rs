//! The index buffer is shared by the world, reflection, shadow and film passes.
//! Build and check it once, before visibility or Metal can consume its ranges.
mod material;
mod validate;
pub use material::Material;

use crate::{Mesh, V, Vertex, abi::ShoreRanges, life, mesh::Skin, street};

pub struct Geometry {
    pub mesh: Mesh,
    pub ranges: ShoreRanges,
}

// Moving branches already use the two anchor lanes for wind. In their
// unused (negative) pose slot, store two 7-bit occlusions. -1 still means
// fully exposed. Decode before interpolation in shaders/plant.h.
pub(crate) fn branch_light(sun: f32, sky: f32) -> f32 {
    let blocked = |x: f32| ((1. - x.clamp(0., 1.)) * 127.).round();
    -1. - blocked(sun) - 128. * blocked(sky)
}

impl Vertex {
    /// The shore renderer groups all static vertices together, including
    /// those carrying per-vertex branch light in the negative range.
    pub fn shore_pose_slot(&self) -> f32 {
        self.animal.max(-1.)
    }
}

pub fn shore() -> Result<(Geometry, street::Stones), String> {
    let mut mesh = Mesh::default();
    let foliage_start = street::greenway(&mut mesh);
    let pavement_start = mesh.indices.len();
    street::pavement(&mut mesh);
    let details_start = mesh.indices.len();
    let stones = street::drift(&mut mesh);
    let animals_start = mesh.indices.len();
    let translucent_start = life::geometry(&mut mesh);
    let ranges = ShoreRanges {
        foliage_start,
        pavement_start,
        details_start,
        animals_start,
        translucent_start,
        end: mesh.indices.len(),
    };
    let scene = Geometry { mesh, ranges };
    scene.validate(false)?;
    Ok((scene, stones))
}

pub fn specimen() -> Result<Geometry, String> {
    let mut mesh = Mesh::default();
    let translucent_start = life::specimen(&mut mesh);
    let ranges = ShoreRanges {
        translucent_start,
        end: mesh.indices.len(),
        ..Default::default()
    };
    let scene = Geometry { mesh, ranges };
    scene.validate(true)?;
    Ok(scene)
}

impl Material {
    pub(crate) fn skin(self, tint: V) -> Skin {
        Skin::new(self as u8, tint)
    }

    // Conservative displacement for streetPose. Grass and twig wind vectors
    // are capped at unit length. The leaf rotation also moves vertices in Y.
    pub fn wind_padding(self, v: &Vertex) -> f32 {
        match self {
            Self::Butterbur => {
                0.10 * ((v.p - V(v.jaw_gill[0], v.p.1, v.jaw_gill[1])).len() + v.motion.abs())
            }
            Self::Sprig => 0.09 * v.motion.abs(),
            Self::ShootLeaf | Self::CrownLeaf | Self::Twig => {
                0.03 * (1. + v.motion.abs() + v.uv[1].powi(2))
            }
            _ => 0.,
        }
    }
}
