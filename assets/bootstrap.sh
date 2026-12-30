#!/bin/sh
# Makes bootstrap.nds and hb.nds in the folder it is given: the two programs of nds-bootstrap
# that run games and homebrew. It has its own license, the GPL 3.0:
# https://github.com/DS-Homebrew/nds-bootstrap
set -eu
folder=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
version=v2.17.0
sum=d4ff8d797787c42e820c6ec599f53e738ad9da7d8c3ce6ab9d86101c2e1cfbf8
zip="build/nds-bootstrap-$version.zip"

mkdir -p build
if [ ! -f "$zip" ]; then
    curl -fL -o "$zip.part" \
        "https://github.com/DS-Homebrew/nds-bootstrap/releases/download/$version/nds-bootstrap.zip"
    mv "$zip.part" "$zip"
fi
echo "$sum  $zip" | shasum -a 256 -c -
unzip -oq "$zip" nds-bootstrap-release.nds nds-bootstrap-hb-release.nds -d build
cargo run -q --example adapt -- games build/nds-bootstrap-release.nds "$folder/bootstrap.nds"
cargo run -q --example adapt -- homebrew build/nds-bootstrap-hb-release.nds "$folder/hb.nds"
