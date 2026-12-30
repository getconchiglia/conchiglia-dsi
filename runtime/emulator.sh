#!/bin/sh
# Runs build/NAME.nds in melonDS until it prints "@@ END", and shows its log.
# Usage: runtime/emulator.sh NAME [SECONDS]
# The emulator gets settings, card and folder of its own in build/emulator: those of the
# user are never touched. What is in build/emulator/card is on the card at the start.
set -eu
cd "$(dirname "$0")/.."
name=$1 seconds=${2:-45}
melonds=${MELONDS:-/Applications/melonDS.app/Contents/MacOS/melonDS}
room=$PWD/build/emulator
settings=$room/home/Library/Preferences/melonDS
mkdir -p "$settings" "$room/card" "$room/web"
echo "hello from the host" >"$room/web/answer.txt"
rm -f "$room/card.bin" "$room/card.bin.idx"
# It writes its settings again when it closes, so they are made anew.
cat >"$settings/melonDS.toml" <<END
[Emu]
DirectBoot = true
ExternalBIOSEnable = false
ConsoleType = 0
[JIT]
Enable = false
[DLDI]
Enable = true
FolderSync = true
FolderPath = "$room/card"
ImagePath = "$room/card.bin"
ImageSize = 1
ReadOnly = false
END
# It refuses to add its card driver if a label in the program says that the space is 16 KB,
# although its driver is smaller. The label is changed in a copy.
python3 - "build/$name.nds" "$room/program.nds" <<'END'
import sys
program = bytearray(open(sys.argv[1], "rb").read())
at = program.find(b"\xED\xA5\x8D\xBF Chishm\0")
program[at + 15] = 15
open(sys.argv[2], "wb").write(program)
END
(cd "$room/web" && exec python3 -m http.server 18080 --bind 127.0.0.1 >"$room/web.log" 2>&1) &
web=$!
# `script` makes the emulator write its log at once instead of keeping it.
HOME=$room/home CFFIXED_USER_HOME=$room/home script -q -t 0 "$room/log.txt" \
    "$melonds" "$room/program.nds" </dev/null >/dev/null 2>&1 &
sleep 1
emulator=$(pgrep -f "$melonds $room/program.nds" | tail -1)
trap 'kill "$web" 2>/dev/null; kill -9 $emulator 2>/dev/null' EXIT
passed=0
until grep -aq '^@@ END' "$room/log.txt" || [ "$passed" -ge "$seconds" ]; do
    sleep 1
    passed=$((passed + 1))
done
grep -a '@@' "$room/log.txt" || echo "The program printed nothing"
grep -aq '^@@ END' "$room/log.txt" || { echo "Not finished after $seconds s"; exit 1; }
! grep -aqE '@@ (FAIL|EXCEPTION|ABORT)|panicked at' "$room/log.txt"
