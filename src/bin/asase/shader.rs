// Both viewers and both backends compile the same model sources. Only the
// vertex interface, resource bindings and entry points depend on the API.
#[cfg(not(windows))]
macro_rules! bindings {
    () => {
        concat!(
            include_str!("../../../native/gpu.h"),
            "\n",
            include_str!(concat!(env!("OUT_DIR"), "/layout.h")),
            "\n",
            include_str!("../../../assets/animal_surface.metal"),
        )
    };
}
#[cfg(windows)]
macro_rules! bindings {
    () => {
        concat!(
            include_str!(concat!(env!("OUT_DIR"), "/model.hlsl")),
            include_str!("../../../native/windows/bindings.hlsl"),
        )
    };
}
pub(super) use bindings;

macro_rules! animals {
    ($taps:literal) => {
        concat!(
            "#define TISSUE_TAPS ",
            stringify!($taps),
            "\n",
            shader::bindings!(),
            include_str!("../../../assets/shaders/shared.h"),
            include_str!(concat!(env!("OUT_DIR"), "/animal-materials.h")),
            include_str!("../../../assets/shaders/noise.h"),
            include_str!("../../../assets/shaders/animal_pose.h"),
            include_str!("../../../assets/shaders/tissue.h"),
            include_str!("../../../assets/shaders/animal_material.h"),
        )
    };
}
pub(super) use animals;
