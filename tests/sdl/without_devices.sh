#!/usr/bin/env bash
# usage: without_devices.sh COMMAND [ARG...]
# Runs COMMAND where SDL finds no real input device: an empty /dev/input and
# /dev/null over every hidraw node, in a private mount namespace. SDL's HIDAPI
# driver opens a Steam Controller directly and switches its mode while open, so
# a test must never reach the owner's devices.
set -euo pipefail
exec unshare --user --map-root-user --mount -- sh -c '
  mount -t tmpfs tmpfs /dev/input || exit 1
  for node in /dev/hidraw*; do
    [ -e "$node" ] || continue
    mount --bind /dev/null "$node" || exit 1
  done
  exec "$@"
' sh "$@"
