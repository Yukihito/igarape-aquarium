use std::{env, path::PathBuf, process::Command};

#[allow(dead_code)]
#[path = "src/bin/asase/action.rs"]
mod action;
#[allow(dead_code)]
#[path = "src/scene/material.rs"]
mod material;

#[path = "src/abi.rs"]
mod abi;
#[allow(dead_code)]
#[path = "src/math.rs"]
mod math;

// build.rs runs on the host. Check the same values on the Rust target,
// in the native bridge, and in the actual shader before its first draw.
fn write_layout_checks(out: &std::path::Path) {
    use std::{
        fmt::Write,
        mem::{align_of, offset_of, size_of},
    };
    let mut rust = String::from("const _: () = { use std::mem::{align_of, offset_of, size_of};\n");
    let mut header = String::from(
        "#ifdef __METAL_VERSION__\n#define AQUA_CHECK(t) static_assert(t, #t)\n#else\n#define AQUA_CHECK(t) _Static_assert(t, #t)\n#endif\n",
    );
    macro_rules! compare {
        ($expr:expr, $native:expr) => {{
            let value = $expr;
            writeln!(rust, "assert!({} == {value});", stringify!($expr)).unwrap();
            writeln!(header, "AQUA_CHECK({} == {value});", $native).unwrap();
        }};
    }
    macro_rules! check {
        ($ty:ident, $($field:ident => $member:ident),+ $(,)?) => {{
            let name = concat!("Aqua", stringify!($ty));
            compare!(size_of::<abi::$ty>(), format!("sizeof({name})"));
            compare!(align_of::<abi::$ty>(), format!("__alignof__({name})"));
            $(compare!(offset_of!(abi::$ty, $field),
                format!("__builtin_offsetof({name}, {})", stringify!($member)));)+
        }};
    }
    check!(Vertex,
        p => position, n => normal, uv => uv, material => material,
        animal => animal, tint => tint, motion => motion, jaw_gill => jawGill);
    check!(Frame,
        eye_time => eyeTime, right_aspect => rightAspect, up_tan => upTan, forward => forward,
        light => light, light_right => lightRight, light_up => lightUp, focus => focus);
    check!(Pose, center => center, attitude => attitude, breathing => breathing, pelvic => pelvic, gaze => gaze);
    check!(ShrimpRig, walking => walking, feeding => feeding, feelers => feelers);
    compare!(abi::CRAWLERS, "AquaCrawlers");
    compare!(abi::TIPS, "AquaTips");
    check!(Feet, tips => tips);
    compare!(abi::CONTACT_HZ, "AquaContactHz");
    header.push_str("AQUA_CHECK(AquaCrawlers % AquaTrackColumns == 0);\n");
    compare!(abi::TRACK_SECONDS, "AquaTrackSeconds");
    check!(Imprint, site => site, cut => cut);
    header.push_str("AQUA_CHECK(sizeof(AquaFeet) <= 4096);\n");
    compare!(abi::PLATE_COUNT, "AquaPlateCount");
    compare!(abi::PROBES, "AquaProbes");
    compare!(abi::PROBE_NODES, "AquaProbeNodes");
    check!(Plates, frames => frames, probes => probes);
    header.push_str("AQUA_CHECK(sizeof(AquaPlates) <= 4096);\n");
    // Metal writes these packets directly into a buffer sized by the native host.
    header.push_str("AQUA_CHECK(sizeof(AquaWindPacket) == 32);\n");
    compare!(abi::SWIM_WAKES, "AquaSwimWakes");
    compare!(abi::WAKE_ARCS, "AquaWakeArcs");
    check!(Wake, body => body, axis => axis, arcs => arcs, rays => rays);
    header.push_str("AQUA_CHECK(sizeof(AquaWake) * AquaSwimWakes <= 4096);\n");
    compare!(abi::BELLY_STATIONS, "AquaBellyStations");
    check!(SwimmerShadow, center => center, belly => belly);
    header.push_str("AQUA_CHECK(sizeof(AquaSwimmerShadow) * AquaSwimWakes <= 4096);\n");
    compare!(abi::SILT_CAPACITY, "AquaSiltCapacity");
    check!(Plume, origin => origin, axis => axis, floor => floor, load => load);
    header.push_str("AQUA_CHECK(sizeof(AquaPlume) * AquaSiltCapacity <= 4096);\n");
    header.push_str("AQUA_CHECK(AquaSiltLobes == 4 * AquaSiltCapacity);\n");
    header.push_str("AQUA_CHECK(sizeof(AquaSiltCloud) <= 4096);\n");
    compare!(abi::SPLASHES, "AquaSplashes");
    compare!(abi::WAVE_COUNT, "AquaWaveCount");
    check!(Waves, trains => trains, ring => ring, splashes => splashes);
    compare!(abi::FEELERS, "AquaFeelers");
    compare!(abi::FEELER_NODES, "AquaFeelerNodes");
    compare!(
        size_of::<[[f32; 4]; abi::FEELER_NODES]>(),
        "__builtin_offsetof(AquaShrimpRig, feelers[1]) - __builtin_offsetof(AquaShrimpRig, feelers)"
    );
    compare!(abi::LEGS, "AquaLegs");
    compare!(abi::JOINTS, "AquaJoints");
    compare!(
        size_of::<[[f32; 4]; abi::JOINTS]>(),
        "__builtin_offsetof(AquaShrimpRig, walking[1])"
    );

    header.push_str("AQUA_CHECK(sizeof(AquaFrame) <= 4096);\n#ifndef __METAL_VERSION__\n");
    check!(Png, data => data, len => len);
    check!(RawMap, data => data, len => len);
    check!(ShoreImages, concrete => concrete, zinc => zinc, plates => plates,
        asphalt => asphalt, silt => silt, humus => humus, bark => bark, sprigs => sprigs,
        danchi => danchi, cuticle => cuticle, fallen => fallen, canopy => canopy, probes => probes, relief => relief,
        power_shadow => powerShadow);
    compare!(abi::SHORE_POSES, "AquaShorePoses");
    check!(ModelDraw, frame => frame, poses => poses, feet => feet, plates => plates);
    check!(ShoreDraw, model => model, waves => waves, wakes => wakes, shadows => shadows,
        plumes => plumes, plume_count => plumeCount);
    check!(Tracks, patches => patches, imprints => imprints, imprint_count => imprintCount);
    check!(ShoreRanges, foliage_start => foliageStart, pavement_start => pavementStart,
        details_start => detailsStart, animals_start => animalsStart,
        translucent_start => translucentStart, end => end);
    compare!(abi::ShoreView::Shadow as u32, "AquaViewShadow");
    compare!(abi::ShoreView::Mirror as u32, "AquaViewMirror");
    compare!(abi::ShoreView::World as u32, "AquaViewWorld");
    check!(Visible, spans => spans, span_count => spanCount);
    compare!(size_of::<[usize; 2]>(), "sizeof(AquaIndexSpan)");
    header.push_str("AQUA_CHECK(sizeof(((AquaModelDraw *)0)->poses) <= 4096);\n");
    check!(Draw,
        frame => frame, waves => waves, poses => poses, pose_bytes => poseBytes, rigs => rigs, rig_bytes => rigBytes);
    writeln!(
        header,
        "enum {{ CanopyX = {}, CanopyZ = {}, CanopyY = {} }};",
        abi::CANOPY_X,
        abi::CANOPY_Z,
        abi::CANOPY_Y
    )
    .unwrap();
    writeln!(
        header,
        "enum {{ BounceX = {}, BounceY = {}, BounceZ = {} }};",
        abi::BOUNCE_X,
        abi::BOUNCE_Y,
        abi::BOUNCE_Z
    )
    .unwrap();
    check!(Scene,
        canopy => canopy, canopy_bytes => canopyBytes, ambient => ambient,
        state => state, vertices => vertices, vertex_bytes => vertexBytes, indices => indices,
        index_count => indexCount, sand_end => sandEnd, opaque_end => opaqueEnd,
        shell_start => shellStart, translucent_start => translucentStart,
        tetra_tail_end => tetraTailEnd,
        reflection_start => reflectionStart, outer_start => outerStart, bubble_count => bubbleCount,
        shader => shader, pigment => pigment, pigment_width => pigmentWidth,
        pigment_height => pigmentHeight, pigment_layers => pigmentLayers);
    check!(Measurement, cpu_ms => cpuMS, gpu_ms => gpuMS, allocated => allocated);
    check!(Benchmark, width => width, height => height, model => model,
        gpu => gpu, os => os, frames => frames);
    check!(Selection, fish_key => fishKey, number => number, count => count);
    header.push_str("#endif\n#undef AQUA_CHECK\n");
    rust.push_str("};\n");
    std::fs::write(out.join("layout.h"), header).unwrap();
    std::fs::write(out.join("layout.rs"), rust).unwrap();
}

fn run(cmd: &mut Command) {
    let status = cmd.status().expect("Apple command line tools are required");
    assert!(status.success(), "native build failed: {cmd:?}");
}

const AQUARIUM: bool = cfg!(feature = "igarape");
const ASASE: bool = cfg!(feature = "asase");
const SPECIMEN: bool = cfg!(feature = "specimen");

fn main() {
    // The library alone needs neither generated headers nor Apple tools.
    println!("cargo:rerun-if-changed=build.rs");
    if !(AQUARIUM || ASASE || SPECIMEN) {
        return;
    }
    println!("cargo:rerun-if-changed=native/draw_passes.h");
    println!("cargo:rerun-if-changed=native/frame_flow.h");
    println!("cargo:rerun-if-changed=native/check_lifetimes.h");
    println!("cargo:rerun-if-changed=native/shore_history.h");
    println!("cargo:rerun-if-changed=native/suspension.h");
    println!("cargo:rerun-if-changed=src/abi.rs");
    println!("cargo:rerun-if-changed=src/math.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    write_layout_checks(&out);
    if ASASE || SPECIMEN {
        write_shore_headers(&out);
    }
    if env::var("TARGET").as_deref() == Ok("x86_64-pc-windows-gnu") {
        assert!(
            ASASE || SPECIMEN,
            "Windows supports asase and specimen only"
        );
        build_windows(&out);
    } else if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_macos(&out);
    } else {
        panic!("Use --no-default-features for the portable Rust library");
    }
}

fn write_shore_headers(out: &std::path::Path) {
    println!("cargo:rerun-if-changed=src/scene/material.rs");
    write_shore_materials(out);
    println!("cargo:rerun-if-changed=src/bin/asase/action.rs");
    let mut header = String::from("#pragma once\ntypedef enum {\n");
    for &action in action::Action::ALL {
        header.push_str(&format!("    Shore{action:?} = {},\n", action as u32));
    }
    header.push_str("} ShoreAction;\n");
    std::fs::write(out.join("shore_actions.h"), header).unwrap();
}

fn write_shore_materials(out: &std::path::Path) {
    use material::Material;
    use std::fmt::Write;
    let mut shared = String::new();
    let mut street = String::new();
    for &mat in Material::ALL {
        let source = if mat.specimen() {
            &mut shared
        } else {
            &mut street
        };
        writeln!(source, "AQUA_CONST float Shore{mat:?} = {}.0;", mat as u8).unwrap();
    }
    for (source, name, include) in [
        (
            &mut street,
            "shoreWind",
            Material::wind as fn(Material) -> bool,
        ),
        (&mut shared, "freeBlade", Material::membrane),
    ] {
        let cases = Material::ALL
            .iter()
            .copied()
            .filter(|&m| include(m))
            .map(|m| format!("k==Shore{m:?}"))
            .collect::<Vec<_>>()
            .join(" || ");
        writeln!(source, "bool {name}(float k) {{ return {cases}; }}").unwrap();
    }
    std::fs::write(out.join("animal-materials.h"), shared).unwrap();
    std::fs::write(out.join("shore-materials.h"), street).unwrap();
}

fn build_macos(out: &std::path::Path) {
    let mut objects = Vec::new();
    let library = out.join("libaquaview.a");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => panic!("unsupported Mac architecture"),
    };
    println!("cargo:rerun-if-env-changed=IGARAPE_TEST_RECOVERY");
    let recovery = env::var("IGARAPE_TEST_RECOVERY").as_deref() == Ok("1");
    if recovery {
        println!("cargo:rerun-if-changed=tests/recovery.h");
    }
    for (enabled, source) in [
        (AQUARIUM, "native/angles.c"),
        (AQUARIUM || ASASE, "native/pixels.m"),
        (AQUARIUM, "native/window.m"),
        (ASASE, "native/asase.m"),
        (ASASE, "native/shore_renderer.m"),
        (SPECIMEN, "native/specimen.m"),
    ] {
        if !enabled {
            continue;
        }
        let object = out
            .join(std::path::Path::new(source).file_name().unwrap())
            .with_extension("o");
        println!("cargo:rerun-if-changed={source}");
        run(Command::new("xcrun")
            .arg("clang")
            .args(recovery.then_some("-DAQUA_TEST_RECOVERY"))
            .args([
                "-arch",
                arch,
                "-fobjc-arc",
                "-O2",
                "-mmacosx-version-min=12.0",
                "-Wall",
                "-Wextra",
                "-Werror=return-type",
                "-I",
            ])
            .arg(out)
            .args(["-c", source, "-o"])
            .arg(&object));
        objects.push(object);
    }
    run(Command::new("xcrun")
        .args(["libtool", "-static", "-o"])
        .arg(&library)
        .args(&objects));
    println!("cargo:rerun-if-changed=native/capture.h");
    println!("cargo:rerun-if-changed=native/frame.h");
    println!("cargo:rerun-if-changed=native/gpu.h");
    println!("cargo:rerun-if-changed=native/scene.h");
    println!("cargo:rerun-if-changed=native/shore_renderer.h");
    println!("cargo:rerun-if-changed=native/metal");
    println!("cargo:rerun-if-changed=native/shore_passes.h");
    println!("cargo:rerun-if-changed=native/metal_draw.h");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=aquaview");
    for framework in ["AppKit", "Foundation", "Metal", "MetalKit", "QuartzCore"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}

fn build_windows(out: &std::path::Path) {
    for path in [
        "native/windows",
        "assets/shore",
        "native/scene.h",
        "native/gpu.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    // The optional Windows experiment supplies precompiled shader blobs.
    // Normal builds neither look for DXC nor reuse a previous experiment.
    println!("cargo:rerun-if-env-changed=IGARAPE_CULL_DXIL");
    println!("cargo:rerun-if-env-changed=IGARAPE_DXR_DXIL");
    println!("cargo:rerun-if-env-changed=IGARAPE_REFLECTION_DXIL");
    println!("cargo:rerun-if-env-changed=IGARAPE_REFRACTION_DXIL");
    println!("cargo:rerun-if-env-changed=IGARAPE_PENUMBRA_DXIL");
    println!("cargo:rerun-if-env-changed=IGARAPE_INDIRECT_DXIL");
    for (name, variable) in [
        ("gi_receiver.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("gi_indirect.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("gi_live.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("gi_creature.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("gi_shell.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("gi_surface.dxil", "IGARAPE_INDIRECT_DXIL"),
        ("receiver.dxil", "IGARAPE_PENUMBRA_DXIL"),
        ("penumbra.dxil", "IGARAPE_PENUMBRA_DXIL"),
        ("live.dxil", "IGARAPE_PENUMBRA_DXIL"),
        ("refraction.dxil", "IGARAPE_REFRACTION_DXIL"),
        ("reflection.dxil", "IGARAPE_REFLECTION_DXIL"),
        ("fullscreen.dxil", "IGARAPE_REFLECTION_DXIL"),
        ("shared.dxil", "IGARAPE_CULL_DXIL"),
        ("wave.dxil", "IGARAPE_CULL_DXIL"),
        ("primary.dxil", "IGARAPE_DXR_DXIL"),
    ] {
        let bytes = env::var_os(variable)
            .or_else(|| {
                (name == "fullscreen.dxil")
                    .then(|| env::var_os("IGARAPE_REFRACTION_DXIL"))
                    .flatten()
            })
            .map(|dir| {
                let path = PathBuf::from(dir).join(name.strip_prefix("gi_").unwrap_or(name));
                println!("cargo:rerun-if-changed={}", path.display());
                std::fs::read(path).unwrap()
            })
            .unwrap_or_default();
        std::fs::write(out.join(name), bytes).unwrap();
    }
    println!("cargo:rerun-if-env-changed=ZIG");
    assert!(
        Command::new("python3")
            .args(["-I", "-S", "-B"])
            .arg("native/windows/shaders.py")
            .arg(out)
            .status()
            .unwrap()
            .success()
    );
    for (enabled, app) in [(SPECIMEN, "specimen"), (ASASE, "asase")] {
        if !enabled {
            continue;
        }
        let obj = out.join(format!("{app}.o"));
        assert!(
            Command::new(env::var_os("ZIG").expect("use tools/gpu/build-windows.sh"))
                .args([
                    "cc",
                    "-target",
                    "x86_64-windows-gnu",
                    "-std=c++17",
                    "-fno-exceptions",
                    "-fno-rtti",
                    "-fms-extensions",
                    "-O2",
                    "-g0",
                    "-I"
                ])
                .arg(out)
                .arg("-c")
                .arg(format!("native/windows/{app}.cpp"))
                .arg("-o")
                .arg(&obj)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-arg-bin={app}={}", obj.display());
        if app == "asase" {
            println!("cargo:rustc-link-arg-bin=asase=-lxinput1_4");
        }
        for lib in [
            "user32",
            "dxgi",
            "d3d12",
            "d3dcompiler_47",
            "ole32",
            "windowscodecs",
            "uuid",
        ] {
            println!("cargo:rustc-link-arg-bin={app}=-l{lib}");
        }
    }
}
