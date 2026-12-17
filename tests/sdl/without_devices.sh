#!/usr/bin/env bash
# usage: without_devices.sh COMMAND [ARG...]
# Runs COMMAND where SDL finds no real input device: an empty /dev/input and
# /dev/null over every hidraw node, in a private mount namespace. SDL's HIDAPI
# driver opens a Steam Controller directly and switches its mode while open, so
# a test must never reach the owner's devices.  The USB device tree is hidden
# too: SDL's HIDAPI start enumerates it through libusb, and reading a sleeping
# hub's sysfs attributes wakes it, which held every SDL start for 8-16 s.
set -euo pipefail
exec unshare --user --map-root-user --mount -- sh -c '
  mount -t tmpfs tmpfs /dev/input || exit 1
  for node in /dev/hidraw*; do
    [ -e "$node" ] || continue
    mount --bind /dev/null "$node" || exit 1
  done
  for tree in /sys/bus/usb/devices /dev/bus/usb; do
    [ -d "$tree" ] || continue
    mount -t tmpfs tmpfs "$tree" || exit 1
  done
  exec "$@"
' sh "$@"
