#!/bin/sh
# Preserve the original default for the standalone viewer.
set -eu
cd "$(dirname "$0")/../.."
[ "$#" -le 1 ] || { echo "usage: $0 [specimen|asase]" >&2; exit 2; }
exec ./project build windows "${1:-specimen}"
