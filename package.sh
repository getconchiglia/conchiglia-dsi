#!/bin/sh
# Builds build/conchiglia-dsi.zip, to be extracted to the root of the SD card.
set -eu
cd "$(dirname "$0")"
# The program for GBA games is another project, cloned beside this one.
gba=${CONCHIGLIA_GBA:-../conchiglia-gba}
[ -x "$gba/build.sh" ] || {
    echo "Conchiglia GBA is not in $gba. CONCHIGLIA_GBA tells where it is." >&2
    exit 1
}
# The launcher tells the user which one it comes with.
known=$(sed -n 's/^pub const VERSION: &str = "\(.*\)";$/\1/p' src/gba.rs)
other=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$gba/Cargo.toml")
[ "$known" = "$other" ] || {
    echo "Conchiglia GBA is $other, but src/gba.rs says $known." >&2
    exit 1
}
./build.sh
"$gba/build.sh"
room=build/package
own=$room/_nds/conchiglia
/bin/rm -rf "$room" build/conchiglia-dsi.zip
mkdir -p "$own"
cp build/conchiglia-dsi.nds "$room/"
assets/bootstrap.sh "$own"
cp "$gba/build/conchiglia-gba.nds" "$own/"
cp assets/gpl/compat.txt assets/gpl/COPYING assets/gba-covers.txt "$own/"
version=$(cargo pkgid | sed 's/.*[#@]//')
# Windows shows it correctly only with its own line ends.
sed "s/@VERSION@/$version/" assets/package.txt | awk '{ printf "%s\r\n", $0 }' >"$own/README.txt"

# The program looks for exactly these.
(cd "$room" && find . -type f | LC_ALL=C sort) >build/package.list
diff build/package.list - <<LIST
./_nds/conchiglia/COPYING
./_nds/conchiglia/README.txt
./_nds/conchiglia/bootstrap.nds
./_nds/conchiglia/compat.txt
./_nds/conchiglia/conchiglia-gba.nds
./_nds/conchiglia/gba-covers.txt
./_nds/conchiglia/hb.nds
./conchiglia-dsi.nds
LIST
(cd "$room" && sed 's|^\./||' ../package.list | zip -qX9 ../conchiglia-dsi.zip -@)
unzip -l build/conchiglia-dsi.zip
