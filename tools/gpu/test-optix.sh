#!/bin/sh
# Only the files named below go to the dedicated render account.
set -eu
cd "$(dirname "$0")/../.."
cfg=$HOME/.ssh/igarape_config
host=igarape-gpu
area=bank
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
        elif [ "$study" = bank ] || [ "$study" = probes ]; then
            if [ "$study" = probes ]; then echo "put tools/gpu/bank.py"; fi
            echo "put tools/gpu/light.settings"
            echo "put $out/geometry.bin"
            if [ "$area" != estate ]; then echo "put assets/asase_sprigs.png"; fi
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
        if [ "$study" = bank ] || [ "$study" = probes ]; then echo "get light.bank"; fi
    } | transfer
    test -s "$out/$image" && test -s "$out/report.json" || exit 1
    if [ "$study" = bank ] || [ "$study" = probes ]; then
        test -s "$out/light.bank"
        product=$area
        if [ "$study" = probes ]; then product=swimmers; fi
        python3 -I -S -B tools/gpu/verify-bake.py "$product" "$out"
        if ! sed -n '/BANK_BAKE_BEGIN GPU/,/BANK_BAKE_END/p' "$out/render.log" |
             grep -i -E 'Path tracing on:.*4070 Ti SUPER.*OptiX'; then
            echo "Could not verify the bake itself on OptiX. Remote job retained: $job" >&2
            exit 1
        fi
    fi
    for stage in "Path tracing" "Denoising"; do
        if ! grep -i -E "$stage on:.*4070 Ti SUPER.*OptiX" "$out/render.log" "$out/cycles.log"; then
            echo "Could not verify $stage on OptiX. Remote job folder retained: $job" >&2
            exit 1
        fi
    done
    if [ "$study" = bank ] || [ "$study" = probes ]; then
        target/release/asase --record-bake "$product" "$out/light.bank"
    fi
    {
        echo "cd $job"
        if [ "$study" = specimen ]; then
            printf 'rm %s\n' scene.json mesh.bin asase_cuticle.png specimen-landmarks.csv control.png
        elif [ "$study" = bank ] || [ "$study" = probes ]; then
            if [ "$study" = probes ]; then echo "rm bank.py"; fi
            printf 'rm %s\n' geometry.bin light.bank light.settings
            if [ "$area" != estate ]; then echo "rm asase_sprigs.png"; fi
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
    --probes)
        area=street
        cargo build --locked --offline --release --bin asase
        root=$(mktemp -d "target/windows-link/probes-XXXXXXXX")
        target/release/asase --export-light street "$root/geometry.bin"
        render "$root" "${root##*/}" probes preview.png
        echo "$PWD/$root/light.bank" ;;
    "--light street"|"--light estate")
        area=$2
        cargo build --locked --offline --release --bin asase
        root=$(mktemp -d "target/windows-link/$area-XXXXXXXX")
        target/release/asase --export-light "$area" "$root/geometry.bin"
        render "$root" "${root##*/}" bank preview.png
        echo "$PWD/$root/light.bank" ;;
    --bank)
        cargo build --locked --offline --release --bin asase
        root=$(mktemp -d target/windows-link/bank-XXXXXXXX)
        target/release/asase --export-bank "$root/geometry.bin"
        render "$root" "${root##*/}" bank preview.png
        cp target/release/asase "$root/asase"
        cat > "$root/水際の間接光.command" <<'SH'
#!/bin/sh
set -eu
cd "$(dirname "$0")"
exec ./asase --bank-light light.bank --view 18 --time 10
SH
        chmod +x "$root/水際の間接光.command"
        echo "$PWD/$root/light.bank"
        echo "./tools/gpu/compare-bank.sh $root" ;;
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
    *) echo "Usage: $0 [--specimen | --bank | --probes | --light street | --light estate]" >&2; exit 2 ;;
esac
