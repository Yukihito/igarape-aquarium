use std::{env, path::PathBuf, process::Command};

fn run(cmd: &mut Command) {
    let status = cmd.status().expect("Apple command line tools are required");
    assert!(status.success(), "native build failed: {cmd:?}");
}

fn main() {
    assert_eq!(env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("macos"));
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("window.o");
    let library = out.join("libaquaview.a");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => panic!("unsupported Mac architecture"),
    };
    run(Command::new("xcrun")
        .args([
            "clang",
            "-arch",
            arch,
            "-fobjc-arc",
            "-O2",
            "-mmacosx-version-min=12.0",
            "-Wall",
            "-Wextra",
            "-Werror=return-type",
            "-c",
            "native/window.m",
            "-o",
        ])
        .arg(&object));
    run(Command::new("xcrun")
        .args(["libtool", "-static", "-o"])
        .arg(&library)
        .arg(&object));
    println!("cargo:rerun-if-changed=native/window.m");
    println!("cargo:rerun-if-changed=native/scene.h");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=aquaview");
    for framework in ["AppKit", "Foundation", "Metal", "MetalKit", "QuartzCore"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
