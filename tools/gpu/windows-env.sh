# Source from the repository root for both the build and header checks.
export ZIG="${ZIG:-$PWD/target/windows-link/stage6/zig-aarch64-macos-0.15.2/zig}"
export ZIG_GLOBAL_CACHE_DIR="$PWD/target/zig-cache"
export ZIG_LOCAL_CACHE_DIR="$PWD/target/zig-local"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$PWD/tools/gpu/link-windows.sh"
