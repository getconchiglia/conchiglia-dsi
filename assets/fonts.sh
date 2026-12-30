#!/bin/sh
# Prepares the fonts that build.rs draws. Needs fonttools.
# Console Sans has every weight in one file, and the program that draws it only knows the
# usual one: here each weight becomes a file, with only the characters that are shown.
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
characters=U+20-7E,U+A0-17F,U+2013,U+2014,U+2018,U+2019,U+201C-201E,U+2026,U+2122,U+20AC
for font in small:550 body:600 title:750; do
    name=${font%%:*}
    fonttools varLib.instancer ConsoleSans.ttf "wght=${font#*:}" -o "$work/$name.ttf" -q
    fonttools subset "$work/$name.ttf" --unicodes="$characters" --layout-features= \
        --no-hinting --output-file="$name.ttf"
done
# The buttons, in the filled variant that the font only offers as a stylistic set:
# A, B, X, Y, then up, down, left and right, then L and R.
buttons="E0A0 E0A1 E0A2 E0A3 E0B9 E0BA E0BB E0BC E0C0 E0C1"
python3 - ConsoleSansExt.otf "$work/keys.otf" $buttons <<'PY'
import sys
from fontTools.ttLib import TTFont
font = TTFont(sys.argv[1])
filled = {}
for lookup in font["GSUB"].table.LookupList.Lookup:
    for table in lookup.SubTable:
        filled.update(getattr(getattr(table, "ExtSubTable", table), "mapping", {}))
for table in font["cmap"].tables:
    for code in (int(button, 16) for button in sys.argv[3:]):
        if code in table.cmap:
            table.cmap[code] = filled["uni%04X" % code]
font.save(sys.argv[2])
PY
fonttools subset "$work/keys.otf" --unicodes="$(echo "$buttons" | tr ' ' ,)" \
    --layout-features= --output-file=keys.otf
