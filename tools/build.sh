# Source from the repository root. All callers run the binaries from the
# same target directory they passed to Cargo, including user overrides.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
mac_bin="$CARGO_TARGET_DIR/release"
win_target=x86_64-pc-windows-gnu
win_bin="$CARGO_TARGET_DIR/$win_target/release"

# Keep cross-linker settings and failure injection out of ordinary builds.
build_mac() (
    unset IGARAPE_TEST_RECOVERY CARGO_BUILD_TARGET
    cargo build --release --locked --offline --no-default-features --features "$1" --bins
)
build_windows() (
    . tools/gpu/windows-env.sh
    cargo build --release --locked --offline --no-default-features --features "$1" --bins --target "$win_target"
)
