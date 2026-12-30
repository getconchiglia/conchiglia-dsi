#!/bin/sh
# Downloads covers with the program in melonDS, from this computer and from the real collection.
# See examples/boxart.rs.
set -eu
cd "$(dirname "$0")/.."
/bin/rm -rf build/emulator/card
cargo run -q --example boxart build/emulator
./build.sh boxart >/dev/null
runtime/emulator.sh boxart 60
