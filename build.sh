#!/bin/sh
# Builds build/NAME.nds. Needs devkitPro with the nds-dev group.
# Without arguments it builds the launcher, with a name the example of that name.
set -eu
cd "$(dirname "$0")"
export DEVKITPRO="${DEVKITPRO:-/opt/devkitpro}"
export DEVKITARM="${DEVKITARM:-$DEVKITPRO/devkitARM}"
export PATH="$DEVKITARM/bin:$DEVKITPRO/tools/bin:$PATH"
name=${1:-conchiglia-dsi}
target=armv5te-nintendo-dsi
export CARGO_TARGET_ARMV5TE_NINTENDO_DSI_LINKER="$PWD/runtime/arm9-gcc.sh"
# For the parts in C of the libraries.
export CC_armv5te_nintendo_dsi=arm-none-eabi-gcc
export AR_armv5te_nintendo_dsi=arm-none-eabi-ar
export CFLAGS_armv5te_nintendo_dsi="-march=armv5te -mtune=arm946e-s -mfloat-abi=soft -O2"

mkdir -p build
# A part of the Wi-Fi library is replaced by the one in vendor/dswifi, which must fit the rest.
replaced=$(arm-none-eabi-ar p "$DEVKITPRO/libnds/lib/libdswifi9.a" sgIP_TCP.o | cksum)
[ "$replaced" = "299180533 56860" ] || {
    echo "The Wi-Fi library is not dswifi 2.1.0: see vendor/dswifi/README.md" >&2
    exit 1
}
include="-I$DEVKITPRO/calico/include -I$DEVKITPRO/libnds/include -D__NDS__"
# shellcheck disable=SC2086
arm-none-eabi-gcc -DARM9 -march=armv5te -mtune=arm946e-s -mthumb -O2 -Wall \
    -Wno-builtin-declaration-mismatch $include -r -nostdlib runtime/arm9.c runtime/camera9.c \
    vendor/dswifi/sgIP_TCP.c -o build/new9.o
# Only when it changes: build.rs watches it, and links again.
cmp -s build/new9.o build/runtime9.o || cp build/new9.o build/runtime9.o
# shellcheck disable=SC2086
arm-none-eabi-gcc -DARM7 -march=armv4t -mthumb -O2 -Wall $include runtime/arm7.c runtime/camera7.c \
    -specs="$DEVKITPRO/calico/share/ds7.specs" -L"$DEVKITPRO/libnds/lib" \
    -L"$DEVKITPRO/calico/lib" -lnds7 -lcalico_ds7 -o build/arm7.elf

if [ "$name" = conchiglia-dsi ]; then
    kind=--bin elf=target/$target/release/$name.elf
else
    kind=--example elf=target/$target/release/examples/$name.elf
fi
# Without the feature that names the functions after a failure, which needs symbols that a
# program for the console does not have.
cargo build --release --target "runtime/$target.json" "$kind" "$name" \
    --features console -Z build-std=std,panic_abort -Z build-std-features= -Z json-target-spec
icon=assets/icon.bmp
[ -f "$icon" ] || icon=$DEVKITPRO/calico/share/nds-icon.bmp
# Without a game code: with one, melonDS takes the program for a game, and gives it no card.
ndstool -c "build/$name.nds" -9 "$elf" -7 build/arm7.elf \
    -b "$icon" "Conchiglia;DS game launcher;Conchiglia project" >/dev/null
ls -l "build/$name.nds"
