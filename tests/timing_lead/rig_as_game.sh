#!/usr/bin/env bash
# Runs the rig with the game's command line, so that the timing-lead tools can
# measure the rig against the reference: RIG and RIG_CYCLES name the binary and
# its cycle table.
exec "${RIG:?}" --cycles "${RIG_CYCLES:?}" --trace-cycles "$@"
