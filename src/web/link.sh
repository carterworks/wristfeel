#!/bin/sh
# Blood exports no `signal_safe` function from a WebAssembly module, and the game needs them.
names=$(sed -n 's/.*@c_symbol("\(.*\)").*/--export=\1/p' "$(dirname "$0")/../platform/offered.blood")
exec wasm-ld "$@" $names --export=memcmp
