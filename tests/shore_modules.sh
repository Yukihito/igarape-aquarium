#!/bin/bash
# Each feature must declare its own prerequisites, regardless of the order
# chosen by the application. No GPU, SSH or running window is needed.
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-both} in
    mac|windows|both) ;;
    *) echo "usage: $0 [mac|windows|both]" >&2; exit 2 ;;
esac

# Old builds can leave other layout.h files next to the current one.
generated_headers() {
    cargo build --locked --offline --release --no-default-features --features asase --bin asase --message-format=json "$@" |
        python3 -I -S -B -c '
import json, sys
dirs = [m["out_dir"] for m in map(json.loads, sys.stdin) if m["reason"] == "build-script-executed"
        and "#igarape@" in m["package_id"]]
directory, = dirs
print(directory)'
}

if [[ ${1:-both} != windows ]]; then
    out=$(generated_headers)
    for file in native/shore_renderer.h native/metal/*.h; do
        echo "$file"
        xcrun clang -fobjc-arc -mmacosx-version-min=12.0 -I "$out" -x objective-c -fsyntax-only -include "$file" /dev/null
    done
fi

if [[ ${1:-both} != mac ]]; then
    . tools/gpu/windows-env.sh
    mkdir -p target
    work=$(mktemp -d target/shore-modules.XXXXXXXX)
    out=$(generated_headers --target x86_64-pc-windows-gnu)
    python3 -I -S -B tools/gpu/reflection-source.py "$work" "$out" underwater --check-release
    python3 -I -S -B tools/gpu/reflection-source.py "$work" "$out" waterside --check-release
    for file in shore_formats visibility grid daylight mirror water ripples wave_queue ray_scene bed lens; do
        echo "native/windows/$file.h"
        echo "#include \"$file.h\"" > "$work/$file.cpp"
        "$ZIG" cc -target x86_64-windows-gnu -std=c++17 -fno-exceptions -fno-rtti -fms-extensions \
            -I native/windows -I "$out" -c "$work/$file.cpp" -o "$work/$file.o"
    done
fi
