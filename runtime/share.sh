#!/bin/sh
# Shares saves between the program in melonDS and this computer, through the real server.
# See examples/share.rs. Usage: runtime/share.sh SOURCES-OF-CONCHIGLIA-CLOUD
# The sources are not changed, and the server only has what is made up here.
set -eu
cd "$(dirname "$0")/.."
sources=$1 port=18766
target=$PWD/build/cloud
data=$target/data
card=build/emulator/card
other=build/emulator/other
cargo build -q --locked --manifest-path "$sources/Cargo.toml" --target-dir "$target"
server=$target/debug/conchiglia-cloud
/bin/rm -rf "$data" "$card" "$other"
mkdir -p "$data"
export CONCHIGLIA_CLOUD_DATA="$data"
password=$("$server" add ada)
# The second address is that of this computer for what runs in the emulator.
"$server" serve --listen "127.0.0.1:$port" --covers false --cheats false \
    --url "http://127.0.0.1:$port" --console-url "http://10.64.0.1:$port" \
    >"$target/log.txt" 2>&1 &
running=$!
trap 'kill "$running"' EXIT
# A token for each of the two.
tokens=$(python3 - "http://127.0.0.1:$port" "$password" <<'END_OF_PYTHON'
import http.cookiejar, json, sys, time, urllib.request
address, password = sys.argv[1:]
jar = urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())
browser = urllib.request.build_opener(jar)
def post(path, data):
    headers = {"Content-Type": "application/json", "x-conchiglia-page": "1"}
    data = json.dumps(data).encode()
    with browser.open(urllib.request.Request(address + path, data, headers)) as answer:
        return json.load(answer)
for _ in range(50):
    try:
        browser.open(address + "/health")
        break
    except OSError:
        time.sleep(0.1)
post("/api/login", {"user": "ada", "password": password})
for name in ["Console", "Computer"]:
    print(post("/api/devices", {"name": name, "console": name == "Console"})["token"])
END_OF_PYTHON
)
# shellcheck disable=SC2086
cargo run -q --example share prepare "$card" "$other" "$port" ada $tokens | tee "$target/share.txt"
./build.sh share >/dev/null
runtime/emulator.sh share 110
cargo run -q --example share check "$card" "$other" | tee -a "$target/share.txt"
! grep -q FAIL "$target/share.txt"
