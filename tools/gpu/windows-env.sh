# Never auto-discover a compiler in historical outputs under target/.
ZIG="${ZIG:-$HOME/.local/opt/zig-aarch64-macos-0.15.2/zig}"
case $ZIG in
    /*) ;;
    *) echo "ZIG には実行ファイルの絶対パスを指定してください" >&2; exit 2 ;;
esac
if [ ! -x "$ZIG" ] || [ "$("$ZIG" version)" != 0.15.2 ]; then
    echo "Zig 0.15.2 が必要です。ZIG=$ZIG を確認してください（docs/build.md）" >&2
    exit 2
fi
export ZIG
export ZIG_GLOBAL_CACHE_DIR="${ZIG_GLOBAL_CACHE_DIR:-$PWD/target/zig-cache}"
export ZIG_LOCAL_CACHE_DIR="${ZIG_LOCAL_CACHE_DIR:-$PWD/target/zig-local}"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$PWD/tools/gpu/link-windows.sh"
