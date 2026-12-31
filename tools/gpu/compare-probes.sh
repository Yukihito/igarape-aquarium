#!/bin/sh
# Reproduce the four combinations while keeping the stage 4 lightmaps enabled.
set -eu
cd "$(dirname "$0")/../.."
cargo build --release --locked --offline --bin asase
bin=target/release/asase
mkdir -p target/windows-link
result=$(mktemp -d target/windows-link/swimmer-light-XXXXXXXX)
echo "$result"
for mode in off probes relief on; do
    dest=$result/$mode
    mkdir "$dest"
    case "$mode" in
        off) set -- --no-probes --no-micro ;;
        probes) set -- --no-micro ;;
        relief) set -- --no-probes ;;
        on) set -- ;;
    esac
    echo "Stage 5 / $mode" > "$dest/revision.txt"
    for scene in folds dive tracks bank; do
        tape=scenes/shore-input/$scene.scene
        if [ "$scene" = tracks ]; then tape=scenes/shore/tracks.scene; fi
        if ! "$bin" "$@" --observe "$tape" "$dest/$scene" 2>"$dest/$scene.log" ||
            grep -q 'asase: skipping' "$dest/$scene.log"; then
            cat "$dest/$scene.log" >&2
            exit 1
        fi
        if [ "$mode" != off ]; then
            for csv in camera pose animals selection contact; do
                cmp "$result/off/$scene/$csv.csv" "$dest/$scene/$csv.csv"
            done
        fi
    done
done
"$bin" --report "$result/on" "$result/off" || [ "$?" -eq 1 ]
test -s "$result/on/compare.html"
cp tools/gpu/probes.html "$result/index.html"
echo "$PWD/$result/index.html"
