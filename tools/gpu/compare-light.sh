#!/bin/sh
# Offline on the Mac. Use the original no-map shader as the control.
set -eu
cd "$(dirname "$0")/../.."
cargo build --locked --offline --release --bin asase
bin=target/release/asase
mkdir -p target/windows-link
result=$(mktemp -d target/windows-link/shore-light-XXXXXXXX)
echo "$result"
for pair in street:8 hillside:10 wood:19 canopy:11 estate:20; do
    printf 'asase %s 10 12 48\n59 mark\n' "${pair#*:}" > "$result/${pair%:*}.scene"
done
for mode in off on; do
    dest=$result/$mode
    mkdir "$dest"
    set --
    if [ "$mode" = off ]; then set -- --no-bounce; fi
    echo "間接光 $mode" > "$dest/revision.txt"
    for scene in street hillside wood canopy estate bank walk; do
        case "$scene" in
            bank) tape=scenes/shore-input/bank.scene ;;
            walk) tape=scenes/shore/walk.scene ;;
            *) tape=$result/$scene.scene ;;
        esac
        /usr/bin/time -l "$bin" "$@" --observe "$tape" "$dest/$scene" 2>"$dest/$scene.log" || {
            cat "$dest/$scene.log" >&2
            exit 1
        }
        if grep -q 'asase: skipping' "$dest/$scene.log"; then
            cat "$dest/$scene.log" >&2
            exit 1
        fi
        if [ "$mode" = on ]; then
            for csv in camera pose animals selection contact; do
                cmp "$result/off/$scene/$csv.csv" "$dest/$scene/$csv.csv"
            done
        fi
    done
done
"$bin" --report "$result/on" "$result/off" || [ "$?" -eq 1 ]
test -s "$result/on/compare.html"
cp tools/gpu/light.html "$result/index.html"
echo "$PWD/$result/index.html"
