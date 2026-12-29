// Keep the inspection library independent of the street and sky sources.
// Expand at compile time so neither viewer joins strings at startup.
macro_rules! animals {
    () => {
        concat!(
            include_str!("../../../native/gpu.h"),
            "\n",
            include_str!(concat!(env!("OUT_DIR"), "/layout.h")),
            "\n",
            include_str!(concat!(env!("OUT_DIR"), "/animal-materials.metal")),
            include_str!("../../../assets/animal_surface.metal"),
            include_str!("../../../assets/animal_pose.metal"),
            include_str!("../../../assets/animal_material.metal"),
        )
    };
}
pub(super) use animals;
