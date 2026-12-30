#!/bin/sh
# Goes through the complete program with the same inputs on this computer and in melonDS,
# and compares what is on the screens. See examples/tour.rs.
set -eu
cd "$(dirname "$0")/.."
card=build/emulator/card
/bin/rm -rf "$card"
cargo run -q --example tour "$card" >build/tour.txt
./build.sh tour >/dev/null
runtime/emulator.sh tour 170 >build/tour-ds.txt || { cat build/tour-ds.txt; exit 1; }
grep -E '@@ (time|memory)' build/tour-ds.txt
for side in tour tour-ds; do
    tr -d '\r' <"build/$side.txt" | grep -E '@@ (shot|launch|check)' >"build/$side.sums"
done
diff build/tour.sums build/tour-ds.sums
echo "$(grep -c shot build/tour.sums) views are the same as on this computer"
