#!/bin/sh
# Reads the QR code of made-up photos in melonDS, which has no camera. See examples/scan.rs.
set -eu
cd "$(dirname "$0")/.."
card=build/emulator/card
/bin/rm -rf "$card"
cargo run -q --release --example scan "$card"
./build.sh scan >/dev/null
runtime/emulator.sh scan 90
