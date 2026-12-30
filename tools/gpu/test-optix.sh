#!/bin/sh
# Only the files named below go to the dedicated render account.
set -eu
cd "$(dirname "$0")/../.."
cfg=$HOME/.ssh/igarape_config
host=igarape-gpu
mkdir -p target/windows-link
transfer() {
    /usr/bin/sftp -F "$cfg" -b - "$host"
}
render() {
    out=$1 job=$2 study=$3 image=$4
    echo "Local results: $out"
    {
        echo "mkdir $job"
        echo "cd $job"
        echo "put tools/gpu/optix_job.py"
        echo "put tools/gpu/$study.py study.py"
        if [ "$study" = specimen ]; then
            echo "put $out/scene.json"
            echo "put $out/mesh.bin"
            echo "put assets/asase_cuticle.png"
            echo "put scenes/specimen-landmarks.csv"
        fi
    } | transfer
    # Send the commands on stdin rather than changing PowerShell execution policy.
    {
        printf "& {\n  Set-Location -LiteralPath '%s' -ErrorAction Stop\n" "$job"
        cat tools/gpu/run-optix.ps1
        printf '\n}\n\n'
    } | /usr/bin/ssh -T -F "$cfg" "$host" 'powershell.exe -NoLogo -NoProfile -NonInteractive -Command -' || {
        echo "Render failed. Remote job folder retained: $job" >&2
        exit 1
    }
    {
        echo "cd $job"
        echo "lcd $out"
        printf 'get %s\n' render.log cycles.log gpu.csv report.json
        echo "get probe.png $image"
        if [ "$study" = specimen ]; then echo "get control.png"; fi
    } | transfer
    test -s "$out/$image" && test -s "$out/report.json" || exit 1
    for stage in "Path tracing" "Denoising"; do
        if ! grep -i -E "$stage on:.*4070 Ti SUPER.*OptiX" "$out/render.log" "$out/cycles.log"; then
            echo "Could not verify $stage on OptiX. Remote job folder retained: $job" >&2
            exit 1
        fi
    done
    {
        echo "cd $job"
        if [ "$study" = specimen ]; then
            printf 'rm %s\n' scene.json mesh.bin asase_cuticle.png specimen-landmarks.csv control.png
        fi
        printf 'rm %s\n' optix_job.py study.py render.log cycles.log gpu.csv report.json probe.png
        echo "cd .."
        echo "rmdir $job"
    } | transfer
    echo "$out/$image"
}
specimen() {
    name=$1
    shift
    target/release/specimen --export "$root/$name" "$@"
    test -s "$root/$name/metal.png"
    render "$root/$name" "${root##*/}-$name" specimen cycles.png
}
case "$*" in
    '') root=$(mktemp -d target/windows-link/optix-XXXXXXXX)
        render "$root" "${root##*/}" optix_probe probe.png ;;
    --specimen)
        cargo build --locked --offline --release --bin specimen
        target/release/specimen --check-landmarks
        root=$(mktemp -d target/windows-link/specimen-XXXXXXXX)
        specimen straight --view 1 --time 59.90
        specimen turn --view 4 --time 4.95 --backlight
        specimen feeding --view 2 --time 26.75
        specimen profile --view 5 --time 59.90
        cp tools/gpu/specimen.html "$root/index.html"
        echo "$PWD/$root/index.html" ;;
    *) echo "Usage: $0 [--specimen]" >&2; exit 2 ;;
esac
