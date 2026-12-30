#!/bin/sh
# One isolated render from the Mac. No tools are installed by this script.
set -eu
cd "$(dirname "$0")/../.."
cfg=$HOME/.ssh/igarape_config
host=igarape-gpu
mkdir -p target/windows-link
out=$(mktemp -d target/windows-link/optix-XXXXXXXX)
job=${out##*/}
echo "Local results: $out"
transfer() {
    /usr/bin/sftp -F "$cfg" -b - "$host"
}
transfer <<EOF
mkdir $job
cd $job
put tools/gpu/optix_probe.py
EOF
# Send the commands on stdin rather than changing PowerShell execution policy.
{
    printf "& {\n  Set-Location -LiteralPath '%s' -ErrorAction Stop\n" "$job"
    cat tools/gpu/run-optix.ps1
    printf '\n}\n\n'
} | /usr/bin/ssh -T -F "$cfg" "$host" 'powershell.exe -NoLogo -NoProfile -NonInteractive -Command -' || {
    echo "Render failed. Remote job folder retained: $job" >&2
    exit 1
}
transfer <<EOF
cd $job
lcd $out
get render.log
get cycles.log
get gpu.csv
get report.json
get probe.png
EOF
test -s "$out/probe.png" && test -s "$out/report.json" || exit 1
for stage in "Path tracing" "Denoising"; do
    if ! grep -i -E "$stage on:.*4070 Ti SUPER.*OptiX" "$out/render.log" "$out/cycles.log"; then
        echo "Could not verify $stage on OptiX. Remote job folder retained: $job" >&2
        exit 1
    fi
done
transfer <<EOF
cd $job
rm optix_probe.py
rm render.log
rm cycles.log
rm gpu.csv
rm report.json
rm probe.png
cd ..
rmdir $job
EOF
echo "$out/probe.png"
