#!/bin/bash
set -eu
args=()
for flag in "$@"; do
    case "$flag" in
        -l:libpthread.a|-lmingw*|-no-pie|-lmsvcrt|-lgcc*|-Wl,-Bdynamic|-Wl,-Bstatic|-nodefaultlibs) ;;
        *) args+=("$flag");;
    esac
done
exec "$ZIG" cc -lunwind -target x86_64-windows-gnu "${args[@]}"
