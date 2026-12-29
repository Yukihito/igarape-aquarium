#!/bin/sh
# Use from the repository root. Runs Metal offscreen without opening a window.
set -eu
export LC_ALL=C
bin=${CARGO_TARGET_DIR:-target}/release
usage() {
    echo "usage: $0 capture NEW_DIR [PATH.scene ...] | report DIR | compare BEFORE AFTER [--strict]" >&2
    exit 2
}
case ${1:-} in
    capture) [ "$#" -ge 2 ] || usage ;;
    report) [ "$#" -eq 2 ] || usage ;;
    compare) [ "$#" -eq 3 ] || { [ "$#" -eq 4 ] && [ "$4" = --strict ]; } || usage ;;
    *) usage ;;
esac
cargo build --release --offline --locked --bin asase --bin specimen
case $1 in
    report) exec "$bin/asase" --report "$2" ;;
    compare)
        before=$2
        after=$3
        shift 3
        exec "$bin/asase" --report "$after" "$before" "$@" ;;
esac
out=$2
shift 2
[ "$#" -gt 0 ] || set -- scenes/shore/*.scene
mkdir -p "$(dirname "$out")"
mkdir "$out"
{
    git rev-parse --short HEAD || echo unknown
    if ! git diff --quiet HEAD --; then echo '+ modified'; fi
    rustc --version
} > "$out/revision.txt"
for scene do
    file=${scene##*/}
    name=${file%.scene}
    [ "$file" = "$name.scene" ] || usage
    if [ "$file" = input.scene ] && [ -f "$(dirname "$scene")/frames.csv" ]; then
        name=$(basename "$(dirname "$scene")")
    fi
    case $name in ''|*[!A-Za-z0-9_-]*) usage ;; esac
    app=$(awk '{sub(/#.*/, "")} NF {print $1; exit}' "$scene")
    case $app in asase|specimen) ;; *) usage ;; esac
    echo "▶ $name"
    "$bin/$app" --observe "$scene" "$out/$name"
done
exec "$bin/asase" --report "$out"
