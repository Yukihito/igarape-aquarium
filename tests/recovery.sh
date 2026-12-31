#!/bin/sh
# From the repository root, on a Mac with Metal. No windows or memory pressure.
set -eu
export IGARAPE_TEST_RECOVERY=1 CARGO_TARGET_DIR="$PWD/target/recovery-build"
cargo build --release --offline --locked --no-default-features --features asase,specimen --bins
bin=$CARGO_TARGET_DIR/release
out=$(mktemp -d target/recovery.XXXXXX)
echo "Results: $out"

capture() {
    echo "$scene $1"
    dir="$out/$scene-$1"
    mkdir "$dir"
    echo "$1" > "$dir/revision.txt"
    "$bin/$app" --observe "$out/$scene.scene" "$dir/view" 2>"$dir/log" || {
        cat "$dir/log" >&2
        exit 1
    }
}

reference() {
    scene=$1
    app=$2
    unset AQUA_FAIL AQUA_REPEAT
    printf '%s\n' "$3" > "$out/$scene.scene"
    capture reference
}

check() {
    export AQUA_FAIL="$1" AQUA_TICK="$2"
    capture "$1-$2${AQUA_REPEAT:+-repeat}"
    grep -F "[$1]" "$dir/log" >/dev/null
    grep -F '描画復旧' "$dir/log" >/dev/null
    if [ -n "${AQUA_REPEAT:-}" ]; then grep -F '2 回連続' "$dir/log" >/dev/null; fi
    if [ "$scene" = road ] || [ "$scene" = fallback ]; then
        # Bake on tick 8, reuse from 9. A failed optional bake delays both by one.
        first=9
        case $1 in road|bakeRoad) first=10 ;; esac
        awk -F, -v first="$first" 'NR>1 && $6!=($1>=first) {exit 1} END {if(NR!=12)exit 1}' "$dir/view/frames.csv"
    fi
    "$bin/asase" --report "$dir" "$out/$scene-reference"
}

reference entry asase 'asase 0 16 0 1
0 mark'
for stage in mirror mirrorSamples mirrorZ worldZ sceneZ shafts samples world command \
             imprints footprints sky wind membranes shadow reflection scene 'reflection mipmaps' \
             'light shafts' adaptation lensImage water lens; do
    check "$stage" 0
done
export AQUA_REPEAT=1
check sceneZ 0

reference sky asase 'asase 12 16 0 1
0 mark'
check highlights 0
check 'bloom mipmaps' 0

reference tracks asase 'asase 13 16 0 1
0 mark'
check lens 0

reference road asase 'asase 0 16 0 11
8 mark
9 mark
10 mark'
check lens 8

# One extra live frame changes exposure history. Freeze adaptation while
# checking that the resulting baked material matches at the same clock.
reference fallback asase 'asase 0 16 0 11
0 pause
9 mark
10 mark'
check road 8
check bakeRoad 8

reference specimen specimen 'specimen 2 - 0 1
0 mark'
for stage in colorMS depthMS command shadow specimen; do check "$stage" 0; done
