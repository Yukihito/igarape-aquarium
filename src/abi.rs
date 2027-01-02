//! CPU layouts shared with build.rs. Keep these independent of the simulation.
use crate::math::V;
use std::ffi::{c_char, c_void};

/// Borrowed embedded PNG, valid for the lifetime of the process.
#[repr(C)]
pub struct Png {
    pub data: *const u8,
    pub len: usize,
}

/// Headerless, uncompressed maps borrowed for the upload.
#[repr(C)]
pub struct RawMap {
    pub data: *const u8,
    pub len: usize,
}

#[repr(C)]
pub struct ShoreImages {
    pub concrete: Png,
    pub zinc: Png,
    pub plates: Png,
    pub asphalt: Png,
    pub silt: Png,
    pub humus: Png,
    pub bark: Png,
    pub sprigs: Png,
    pub danchi: Png,
    pub cuticle: Png,
    pub fallen: Png,
    pub canopy: Png,
    pub probes: RawMap,
    pub relief: RawMap,
    pub power_shadow: RawMap, // R8 coverage in projected metres
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Pose {
    pub center: [f32; 4],
    pub attitude: [f32; 4],
    // Fish: jaw excursion, gill lift, yaw rate and pectoral spread.
    // Shrimp use the same four lanes for body and tail motion.
    // Food: world position and radius of the detached bite.
    pub breathing: [f32; 4],
    // Angelfish pelvic fins: filtered forward speed and yaw rate,
    // first near the base and then at the trailing tips.
    // Tetras have no trailing filaments: nearby diffuse RGB and its weight.
    // Food: local normal of the chipped face, or zero for a whole grain.
    pub pelvic: [f32; 4],
    // Fish: forward yaw in radians on the -Z and +Z sides, then
    // the local X and absolute Z of the eyeball rotation centres.
    pub gaze: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Vertex {
    pub p: V,
    pub n: V,
    pub uv: [f32; 2],
    pub material: f32,
    pub animal: f32,
    pub tint: V,
    pub motion: f32,
    pub jaw_gill: [f32; 2],
}

#[repr(C, align(16))]
#[derive(Default, Debug, PartialEq)]
pub struct Frame {
    pub eye_time: [f32; 4],
    pub right_aspect: [f32; 4],
    pub up_tan: [f32; 4],
    pub forward: [f32; 4],
    pub light: [f32; 4],
    pub light_right: [f32; 4],
    pub light_up: [f32; 4],
    pub focus: [f32; 4],
}

pub const FEELERS: usize = 4;
pub const FEELER_NODES: usize = 21;
pub const LEGS: usize = 6;
pub const JOINTS: usize = 4;

/// Exactly one animal. The population is not part of the GPU element layout.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct ShrimpRig {
    pub walking: [[[f32; 4]; JOINTS]; LEGS],
    // Food position in shell coordinates, meal blend, grip, radius and left/right brush heights.
    pub feeding: [[f32; 4]; 2],
    pub feelers: [[[f32; 4]; FEELER_NODES]; FEELERS],
}

// Displacements (millimetres) and return stroke weight of each planted foot.
pub const CRAWLERS: usize = 8;
pub const TIPS: usize = 32;
#[repr(C, align(16))]
#[derive(Default, Clone, Copy)]
pub struct Feet {
    pub tips: [[[f32; 4]; TIPS]; CRAWLERS],
}

// Local XZ, patch index and load time. Rake direction, half-length in mm, pressure.
pub const CONTACT_HZ: usize = 8;
pub const TRACK_SECONDS: usize = 30;
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imprint {
    pub site: [f32; 4],
    pub cut: [f32; 4],
}

// Head, seven tergites and pygidium. (cos, sin, dx, dy) in model mm.
pub const PLATE_COUNT: usize = 9;
pub const PROBES: usize = 4;
pub const PROBE_NODES: usize = 5;
#[repr(C, align(16))]
#[derive(Default, Clone, Copy)]
pub struct Plates {
    pub frames: [[[f32; 4]; PLATE_COUNT]; CRAWLERS],
    // Root is fixed. Each subsequent node stores local displacement in mm and yaw.
    pub probes: [[[[f32; 4]; PROBE_NODES]; PROBES]; CRAWLERS],
}

// Asase only. Two groups of lobes on each side, two beats of history.
pub const SWIM_WAKES: usize = 3;
pub const WAKE_ARCS: usize = 8;
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wake {
    pub body: [f32; 4],              // centre XZ, bow slope, squared extent
    pub axis: [f32; 4],              // heading XZ, size, active arc count
    pub arcs: [[f32; 4]; WAKE_ARCS], // origin XZ, radius, peak slope
    pub rays: [[f32; 4]; WAKE_ARCS], // direction XZ, wavenumber, age
}

pub const BELLY_STATIONS: usize = 5;
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwimmerShadow {
    pub center: [f32; 4], // origin XYZ and scale of the local light map
    pub belly: [[f32; 4]; BELLY_STATIONS], // underside XYZ and half breadth
}

// Fixed upper bound for one Metal setVertexBytes upload.
pub const SILT_SAMPLES: usize = 20;
pub const SILT_CAPACITY: usize = SWIM_WAKES * SILT_SAMPLES;
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plume {
    pub origin: [f32; 4], // centre XZ, size, age
    pub axis: [f32; 4],   // heading XZ, seed, outward impulse
    pub floor: [f32; 4],  // bed heights at front L/R and rear L/R
    pub load: [f32; 4],   // entrainment at the same four sites
}

pub const SPLASHES: usize = 8;
pub const WAVE_COUNT: usize = 8;

#[repr(C, align(16))]
#[derive(Debug, PartialEq)]
pub struct Waves {
    pub trains: [[f32; 4]; WAVE_COUNT],
    pub ring: [f32; 4],
    pub splashes: [[f32; 4]; SPLASHES],
}

// CPU-owned copies for one encoding. Only individual fields are uploaded.
// 11 animals, three 13-joint spines and one prey. Checked against life::POSE_COUNT.
pub const SHORE_POSES: usize = 51;

#[repr(C)]
pub struct ModelDraw {
    pub frame: Frame,
    pub poses: [Pose; SHORE_POSES],
    pub feet: Feet,
    pub plates: Plates,
}

#[repr(C)]
pub struct ShoreDraw {
    pub model: ModelDraw,
    pub waves: Waves,
    pub wakes: [Wake; SWIM_WAKES],
    pub shadows: [SwimmerShadow; SWIM_WAKES],
    pub plumes: [Plume; SILT_CAPACITY],
    pub plume_count: usize,
}

// Both slices expire at the next call on the same simulation. Counts are
// elements, never bytes. The native bridge consumes each slice immediately.
#[repr(C, align(16))]
pub struct Tracks {
    pub patches: [[f32; 4]; CRAWLERS],
    pub imprints: *const Imprint,
    pub imprint_count: usize,
}

/// Section starts in the shore index buffer. The first section begins at
/// zero. In the specimen viewer only the animal and translucent sections exist.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct ShoreRanges {
    pub foliage_start: usize,
    pub pavement_start: usize,
    pub details_start: usize,
    pub animals_start: usize,
    pub translucent_start: usize,
    pub end: usize,
}

/// Visibility queries cross the C boundary as raw u32, never pipeline indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ShoreView {
    Shadow = 0,
    Mirror = 1,
    World = 2,
}

impl TryFrom<u32> for ShoreView {
    type Error = ();

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        [Self::Shadow, Self::Mirror, Self::World]
            .into_iter()
            .find(|&view| view as u32 == raw)
            .ok_or(())
    }
}

#[repr(C)]
pub struct Visible {
    pub spans: *const [usize; 2],
    pub span_count: usize,
}

#[repr(C)]
pub struct Draw {
    pub frame: Frame,
    pub waves: Waves,
    pub poses: *const Pose,
    pub pose_bytes: usize,
    pub rigs: *const ShrimpRig,
    pub rig_bytes: usize,
}

#[repr(C)]
#[derive(Default)]
pub struct Selection {
    pub fish_key: u32,
    pub number: u32,
    pub count: u32,
}

pub const BOUNCE_X: usize = 23;
pub const BOUNCE_Y: usize = 8;
pub const BOUNCE_Z: usize = 16;
pub const CANOPY_X: usize = 176;
pub const CANOPY_Z: usize = 120;
pub const CANOPY_Y: usize = 56;

#[repr(C)]
pub struct Scene {
    pub canopy: *const u8,
    pub canopy_bytes: usize,
    pub ambient: RawMap,
    pub state: *mut c_void,
    pub vertices: *const Vertex,
    pub vertex_bytes: usize,
    pub indices: *const u32,
    pub index_count: usize,
    pub sand_end: usize,
    pub opaque_end: usize,
    pub shell_start: usize,
    pub translucent_start: usize,
    pub tetra_tail_end: usize,
    pub reflection_start: usize,
    pub outer_start: usize,
    pub bubble_count: usize,
    pub shader: *const c_char,
    pub pigment: *const u8,
    pub pigment_width: usize,
    pub pigment_height: usize,
    pub pigment_layers: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Measurement {
    pub cpu_ms: f64,
    pub gpu_ms: f64,
    pub allocated: u64,
}

#[repr(C)]
pub struct Benchmark {
    pub width: u32,
    pub height: u32,
    pub model: [u8; 128],
    pub gpu: [u8; 128],
    pub os: [u8; 128],
    pub frames: [Measurement; 35],
}

// Keep the portable size report usable before any textures are fetched.
#[test]
fn transfer_sizes_match_readme() {
    let rig = ShrimpRig::default();
    let sizes = [
        ("Frame", size_of::<Frame>()),
        ("Pose", size_of::<Pose>()),
        ("ShrimpRig", size_of::<ShrimpRig>()),
        ("ShrimpRig.walking", size_of_val(&rig.walking)),
        ("ShrimpRig.feeding", size_of_val(&rig.feeding)),
        ("ShrimpRig.feelers", size_of_val(&rig.feelers)),
    ];
    for (name, bytes) in sizes {
        let vectors = bytes / size_of::<[f32; 4]>();
        let row = format!("| `{name}` | {bytes} | {vectors} |");
        println!("{row}");
        assert!(
            include_str!("../README.md").contains(&row),
            "update README.md with {row}"
        );
        #[cfg(any(feature = "igarape", feature = "asase", feature = "specimen"))]
        if !name.contains('.') {
            let check = format!("AQUA_CHECK(sizeof(Aqua{name}) == {bytes});");
            assert!(
                include_str!(concat!(env!("OUT_DIR"), "/layout.h")).contains(&check),
                "{check}"
            );
        }
    }
}
