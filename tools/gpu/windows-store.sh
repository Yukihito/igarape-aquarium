#!/bin/sh
# Send the repository's own script on stdin, as with run-optix.ps1.
set -eu
cd "$(dirname "$0")/../.."
case "${1:-}" in
    setup|status|inventory)
        [ "$#" -eq 1 ] || exit 2
        amount=0 ;;
    check)
        [ "$#" -eq 2 ] || exit 2
        case "$2" in ''|*[!0-9]*) exit 2 ;; esac
        amount=$2 ;;
    *) echo "usage: $0 setup|status|inventory|check REQUIRED_MiB" >&2; exit 2 ;;
esac
{
    printf "& {\n"
    cat tools/gpu/windows-store.ps1
    printf "\n} '%s' '%s'\n\n" "$1" "$amount"
} | /usr/bin/ssh -T -o BatchMode=yes -o ConnectTimeout=10 -F "$HOME/.ssh/igarape_config" igarape-gpu \
    'powershell.exe -NoLogo -NoProfile -NonInteractive -Command -'
