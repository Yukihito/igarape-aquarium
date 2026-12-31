#!/bin/sh
# Replay on the Mac alone. Keep this separate from the Windows bake.
set -eu
cd "$(dirname "$0")/../.."
[ "$#" -eq 1 ] && [ -f "$1/light.bank" ] || {
    echo "Usage: $0 target/windows-link/bank-XXXXXXXX" >&2
    exit 2
}
root=$1
cargo build --locked --offline --release --bin asase
bin=target/release/asase
result=$(mktemp -d "$root/compare-XXXXXXXX")
for mode in off on; do
    dest=$result/$mode
    mkdir "$dest"
    set -- --no-bounce
    title="間接光 OFF"
    if [ "$mode" = on ]; then
        set -- --bank-light "$root/light.bank"
        title="間接光 ON"
    fi
    echo "$title" > "$dest/revision.txt"
    for scene in bank kerb; do
        /usr/bin/time -l "$bin" "$@" --observe "scenes/shore-input/$scene.scene" "$dest/$scene" 2>"$dest/$scene.log" || {
            cat "$dest/$scene.log" >&2
            exit 1
        }
    done
done
for scene in bank kerb; do
    for csv in camera pose animals selection contact; do
        cmp "$result/off/$scene/$csv.csv" "$result/on/$scene/$csv.csv"
    done
done
# Pixel differences are expected. Invalid inputs or incomplete reports fail.
"$bin" --report "$result/on" "$result/off" || [ "$?" -eq 1 ]
test -s "$result/on/compare.html"
cp tools/gpu/bank.html "$result/index.html"
echo "$result/index.html"
