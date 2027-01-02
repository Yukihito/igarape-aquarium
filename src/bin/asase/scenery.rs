//! Source order follows function dependencies, not frame execution order.
//! Both APIs compile the same atmosphere and water model. Metal entry
//! points live next to their materials, D3D12 adapts only the parts it uses.
use super::shader;

macro_rules! scenery {
    () => {
        concat!(
            include_str!("../../../assets/shore_projection.h"),
            include_str!("../../../assets/shaders/sky.h"),
            include_str!("../../../assets/shaders/gust.h"),
            include_str!("../../../assets/shaders/plant.h"),
            include_str!("../../../assets/shaders/bank.h"),
            include_str!("../../../assets/shaders/wind_waves.h"),
            include_str!("../../../assets/shaders/contact_waves.h"),
            include_str!("../../../assets/shaders/caustics.h"),
            include_str!("../../../assets/shaders/crawler_light.h"),
        )
    };
}
#[cfg(windows)]
pub(super) const SHADER: &str = concat!(
    shader::animals!(4),
    include_str!(concat!(env!("OUT_DIR"), "/street-buffers.hlsl")),
    include_str!(concat!(env!("OUT_DIR"), "/shore-materials.h")),
    include_str!("../../../native/windows/street.hlsl"),
    scenery!(),
    include_str!(concat!(env!("OUT_DIR"), "/scenery.hlsl")),
    include_str!("../../../native/windows/waterline.hlsl"),
    include_str!("../../../native/windows/asase.hlsl"),
    include_str!("../../../native/windows/visibility.hlsl"),
);
#[cfg(not(windows))]
pub(super) const SHADER: &str = concat!(
    shader::animals!(4),
    include_str!(concat!(env!("OUT_DIR"), "/shore-materials.h")),
    scenery!(),
    include_str!("../../../assets/asase_sky.metal"),
    include_str!("../../../assets/shore/geometry.metal"),
    include_str!("../../../assets/shore/membrane.metal"),
    include_str!("../../../assets/shore/views.metal"),
    include_str!("../../../assets/shore/shadow.metal"),
    include_str!("../../../assets/shore/sediment.metal"),
    include_str!("../../../assets/shore/daylight.metal"),
    include_str!("../../../assets/shore/cracks.metal"),
    include_str!("../../../assets/shore/pavement.metal"),
    include_str!("../../../assets/shore/fracture.metal"),
    include_str!("../../../assets/shore/wind_grid.metal"),
    include_str!("../../../assets/shore/relief.metal"),
    include_str!("../../../assets/shore/bark.metal"),
    include_str!("../../../assets/shore/hardware.metal"),
    include_str!("../../../assets/shore/foliage.metal"),
    include_str!("../../../assets/shore/undergrowth.metal"),
    include_str!("../../../assets/shore/cuticle_relief.metal"),
    include_str!("../../../assets/shore/irradiance.metal"),
    include_str!("../../../assets/shore/verge.metal"),
    include_str!("../../../assets/shore/road_material.metal"),
    include_str!("../../../assets/shore/tracks.metal"),
    include_str!("../../../assets/shore/bounce.metal"),
    include_str!("../../../assets/shore/road_lighting.metal"),
    include_str!("../../../assets/shore/surface.metal"),
    include_str!("../../../assets/shore/shafts.metal"),
    include_str!("../../../assets/shore/glare.metal"),
    include_str!("../../../assets/shore/grain.metal"),
    include_str!("../../../assets/shore/adaptation.metal"),
    include_str!("../../../assets/shore/focus.metal"),
    include_str!("../../../assets/shore/suspension.metal"),
    include_str!("../../../assets/shore/water.metal"),
    include_str!("../../../assets/shore/develop.metal"),
);

#[cfg(all(test, not(windows)))]
#[test]
fn every_street_module_is_embedded_once() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/shore");
    for part in std::fs::read_dir(directory).unwrap() {
        let path = part.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "metal") {
            let source = std::fs::read_to_string(&path).unwrap();
            assert_eq!(SHADER.matches(&source).count(), 1, "{}", path.display());
        }
    }
}
