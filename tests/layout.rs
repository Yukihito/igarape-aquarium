//! Mutate only the receiver, without linking or executing incompatible code.
#![cfg(target_os = "macos")]

use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn native_compiler_rejects_layout_drift() {
    let source = include_str!("../native/scene.h")
        .replace("#pragma once", "")
        .replace("#include \"gpu.h\"", include_str!("../native/gpu.h"));
    for (old, new, ty) in [
        ("AquaViewMirror=1", "AquaViewMirror=9", "AquaViewMirror"),
        ("eyeTime, rightAspect", "rightAspect, eyeTime", "AquaFrame"),
        ("center, attitude", "attitude, center", "AquaPose"),
        ("breathing, pelvic", "pelvic, breathing", "AquaPose"),
        ("position, normal", "normal, position", "AquaVertex"),
        (
            "poses[AquaShorePoses]",
            "poses[AquaShorePoses-1]",
            "AquaModelDraw",
        ),
        (
            "AquaFeet feet;\n    AquaPlates plates;",
            "AquaPlates plates; AquaFeet feet;",
            "AquaModelDraw",
        ),
        (
            "wakes[AquaSwimWakes]",
            "wakes[AquaSwimWakes-1]",
            "AquaShoreDraw",
        ),
        (
            "shadows[AquaSwimWakes]",
            "shadows[AquaSwimWakes-1]",
            "AquaShoreDraw",
        ),
        (
            "plumes[AquaSiltCapacity]",
            "plumes[AquaSiltCapacity-1]",
            "AquaShoreDraw",
        ),
        (
            "patches[AquaCrawlers]",
            "patches[AquaCrawlers-1]",
            "AquaTracks",
        ),
        (
            "detailsStart, animalsStart",
            "animalsStart, detailsStart",
            "AquaShoreRanges",
        ),
        ("AquaIndexSpan[2]", "AquaIndexSpan[3]", "AquaIndexSpan"),
        (
            "const AquaIndexSpan *spans; size_t spanCount;",
            "size_t spanCount; const AquaIndexSpan *spans;",
            "AquaVisible",
        ),
        ("frames[35]", "frames[34]", "AquaBenchmark"),
        ("asphalt, silt", "silt, asphalt", "AquaShoreImages"),
        ("humus, bark", "bark, humus", "AquaShoreImages"),
        ("sprigs, danchi", "danchi, sprigs", "AquaShoreImages"),
        ("danchi, cuticle", "cuticle, danchi", "AquaShoreImages"),
        ("AquaRawMap ambient;", "AquaRawMap ambient[2];", "AquaScene"),
        ("fallen, canopy", "canopy, fallen", "AquaShoreImages"),
        ("probes, relief", "relief, probes", "AquaShoreImages"),
        ("relief, powerShadow", "powerShadow, relief", "AquaShoreImages"),
        (
            "size_t len; } AquaRawMap",
            "uint8_t pad; size_t len; } AquaRawMap",
            "AquaRawMap",
        ),
        (
            "size_t len; } AquaPng",
            "uint8_t pad; size_t len; } AquaPng",
            "AquaPng",
        ),
        (
            "feelers[AquaFeelers][AquaFeelerNodes]",
            "feelers[AquaFeelerNodes][AquaFeelers]",
            "AquaShrimpRig",
        ),
        (
            "belly[AquaBellyStations]",
            "belly[AquaBellyStations+1]",
            "AquaSwimmerShadow",
        ),
        ("arcs[AquaWakeArcs]", "arcs[AquaWakeArcs+1]", "AquaWake"),
        (
            "origin, axis, floor, load",
            "origin, axis, load, floor",
            "AquaPlume",
        ),
        ("feeding[2]", "feeding[3]", "AquaShrimpRig"),
        (
            "trains[AquaWaveCount]",
            "trains[AquaWaveCount+1]",
            "AquaWaves",
        ),
        (
            "AquaFrame frame;",
            "AquaFrame frame; float extra;",
            "AquaDraw",
        ),
    ] {
        let changed = source.replacen(old, new, 1);
        assert_ne!(source, changed);
        let mut clang = Command::new("xcrun")
            .args([
                "clang",
                "-x",
                "objective-c",
                "-fsyntax-only",
                "-I",
                env!("OUT_DIR"),
                "-",
            ])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        clang
            .stdin
            .take()
            .unwrap()
            .write_all(changed.as_bytes())
            .unwrap();
        let result = clang.wait_with_output().unwrap();
        let diagnostic = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success()
                && diagnostic.contains("static assertion")
                && diagnostic.contains(ty),
            "{diagnostic}"
        );
    }
}

#[test]
fn shore_pipelines_match_the_visibility_queries_and_render_targets() {
    let executable = std::path::Path::new(env!("OUT_DIR")).join("shore-pass-test");
    let status = Command::new("xcrun")
        .args([
            "clang",
            "-I",
            "native",
            "-I",
            env!("OUT_DIR"),
            "-fobjc-arc",
            "tests/shore_passes.m",
            "-framework",
            "Metal",
            "-framework",
            "Foundation",
            "-o",
        ])
        .arg(&executable)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(executable).status().unwrap().success());
}

#[test]
fn frame_dependencies_cover_both_backends_and_optional_passes() {
    let executable = std::path::Path::new(env!("OUT_DIR")).join("frame-flow-test");
    let status = Command::new("xcrun")
        .args(["clang", "-I", "native", "tests/frame_flow.c", "-o"])
        .arg(&executable)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(executable).status().unwrap().success());
}

#[test]
fn shore_history_handles_cancelled_frames_and_independent_clocks() {
    let executable = std::path::Path::new(env!("OUT_DIR")).join("shore-history-test");
    let status = Command::new("xcrun")
        .args([
            "clang",
            "-I",
            "native",
            "-I",
            env!("OUT_DIR"),
            "tests/shore_history.c",
            "-o",
        ])
        .arg(&executable)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(executable).status().unwrap().success());
}

#[test]
fn suspended_silt_stays_with_its_emission_and_expires() {
    let executable = std::path::Path::new(env!("OUT_DIR")).join("suspension-test");
    let status = Command::new("xcrun")
        .args([
            "clang",
            "-I",
            "native",
            "-I",
            env!("OUT_DIR"),
            "tests/suspension.c",
            "-o",
        ])
        .arg(&executable)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(executable).status().unwrap().success());
}
