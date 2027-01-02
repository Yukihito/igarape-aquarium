#!/bin/sh
# Compile the embedded sources against the renderer's real pipeline descriptions.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-both}" in
    mac|windows|both) ;;
    *) echo "usage: $0 [mac|windows|both]" >&2; exit 2 ;;
esac
case ${2:-} in ""|--runtime) ;; *) exit 2 ;; esac
[ "$#" -le 2 ] || exit 2
mkdir -p target/windows-link
out=$(mktemp -d target/windows-link/shaders-XXXXXXXX)
echo "Logs: $out"
if [ "${1:-both}" != windows ]; then
    build_mac asase,specimen
    for app in asase specimen; do
        "$mac_bin/$app" --check-shaders > "$out/mac-$app.csv"
        cat "$out/mac-$app.csv"
        if [ "${2:-}" = --runtime ]; then
            IGARAPE_TEST_LIFETIMES=1 "$mac_bin/$app" > "$out/mac-$app.log"
            grep '^lifetimes,Metal,.*OK' "$out/mac-$app.log"
        fi
    done
fi
if [ "${1:-both}" != mac ]; then
    build_windows asase,specimen
    cp "$win_bin/asase.exe" "$win_bin/specimen.exe" "$out/"
    cfg=$HOME/.ssh/igarape_config
    job=${out##*/}
    prepare_windows_job "$job" 256
    /usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/asase.exe
put $out/specimen.exe
END
    for app in asase specimen; do
        /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && $app.exe --check-shaders" > "$out/win-$app.csv"
        grep -q "^OK,$app" "$out/win-$app.csv"
        cat "$out/win-$app.csv"
        if [ "${2:-}" = --runtime ]; then
            /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && set IGARAPE_TEST_LIFETIMES=1&& $app.exe && set IGARAPE_TEST_LIFETIMES=&& set IGARAPE_TEST_WINDOW=1&& $app.exe" > "$out/win-$app.log"
            grep '^lifetimes,D3D12,.*OK' "$out/win-$app.log"
            grep '^Win32 .*OK' "$out/win-$app.log"
        fi
    done
fi

# Opt in per checkout. Never publish a shader-only trial or a failed runtime test.
if [ "${1:-both}" != mac ] && [ "${2:-}" = --runtime ] &&
    viewer=$(git config --local --get igarape.windowsViewerSid); then
    case "$viewer" in ''|*[!S0-9-]*) echo 'Invalid viewer SID' >&2; exit 1 ;; esac
    asase=$(shasum -a 256 "$out/asase.exe")
    specimen=$(shasum -a 256 "$out/specimen.exe")
    result=$(
        {
            printf '& {\n'
            cat tools/gpu/windows-apps.ps1
            printf "\n} '%s' '%s' '%s' '%s'\n\n" "$job" "$viewer" "${asase%% *}" "${specimen%% *}"
        } | /usr/bin/ssh -T -o BatchMode=yes -o StrictHostKeyChecking=yes -F "$cfg" igarape-gpu \
            'powershell.exe -NoLogo -NoProfile -NonInteractive -Command -'
    )
    printf '%s\n' "$result" | tr -d '\r' | tee "$out/apps.log"
    grep -qx 'Apps verified' "$out/apps.log"
fi
