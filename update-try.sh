#!/bin/bash
# Tries a real update: an older copy is installed, finds this version on a pretend GitHub, and has to become it. ./update-try.sh
# After ./build.sh. Only on GitHub's machines: it installs the app and changes its settings.
set -eo pipefail
cd "$(dirname "$0")"
[ -n "$GITHUB_ACTIONS" ] || { echo "Not on your own PC: this installs and removes Chuckhole Grab."; exit 1; }
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
NEW=$PWD/out/Chuckhole-Grab-Setup-$V.exe
APP=$(cygpath -u "$LOCALAPPDATA")/Programs/ChuckholeGrab/ChuckholeGrab.exe
HOME_DIR=$(cygpath -u "$LOCALAPPDATA")/ChuckholeGrab
W=$(mktemp -d); PORT=8137
export MSYS2_ARG_CONV_EXCL='-D;/S;/R'
sum() { sha256sum "$1" | cut -d' ' -f1; }
version() { powershell -NoProfile -Command "(Get-Item '$(cygpath -w "$APP")').VersionInfo.ProductVersion" | tr -d '\r\n '; }
running() { tasklist //FI "IMAGENAME eq ChuckholeGrab.exe" | grep -c ChuckholeGrab.exe || true; }
stop() { echo "!! $*"; cat "$HOME_DIR/log.txt" "$W/server.log" 2>/dev/null || true; exit 1; }
# Waits for it, up to so many seconds.
until_() { local n=$1; shift; for _ in $(seq "$n"); do "$@" && return 0; sleep 1; done; return 1; }

echo "== An older copy, that looks for updates here"
mkdir "$W/old"
git archive HEAD | tar -x -C "$W/old"
sed -i '0,/^version = .*/s//version = "0.0.1"/' "$W/old/Cargo.toml"
sed -i '/^name = "chuckhole-grab"$/{n;s/.*/version = "0.0.1"/}' "$W/old/Cargo.lock"
sed -i "s/\"$V\"/\"0.0.1\"/" "$W/old/app.rc"
(cd "$W/old" && CARGO_TARGET_DIR="$(cygpath -m "$PWD")/target" GRAB_SITE=http://127.0.0.1:$PORT ./build.sh > "$W/build.log" 2>&1) || { tail -40 "$W/build.log"; exit 1; }
OLD=$W/old/out/Chuckhole-Grab-Setup-0.0.1.exe

mkdir -p "$W/files"
cat > "$W/server.py" <<PY
import http.server, os, sys
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(s):
        if s.path == "/releases/latest": s.send_response(302); s.send_header("Location", "/releases/tag/v$V"); s.end_headers()
        else: s.path = "/" + os.path.basename(s.path); super().do_GET()
os.chdir(sys.argv[1]); http.server.ThreadingHTTPServer(("127.0.0.1", $PORT), H).serve_forever()
PY
python "$(cygpath -w "$W/server.py")" "$(cygpath -w "$W/files")" 2>> "$W/server.log" &
SERVER=$!; trap 'kill $SERVER 2>/dev/null || true' EXIT

echo "== One with the wrong sum isn't installed"
cp "$NEW" "$W/files/Chuckhole-Grab-Setup.exe"
echo "$(printf 'ab%.0s' $(seq 32)) *Chuckhole-Grab-Setup.exe" > "$W/files/Chuckhole-Grab-Setup.exe.sha256"
"$OLD" /S; WAS=$(sum "$APP")
[ "$(version)" = 0.0.1 ] || stop "The older copy says it is $(version)"
"$APP" &
until_ 60 grep -qs "wasn't the file it should be" "$HOME_DIR/log.txt" || stop "It didn't notice the wrong file"
[ "$(sum "$APP")" = "$WAS" ] && [ "$(running)" = 1 ] || stop "The wrong file did something"
"$APP" --quit; sleep 3

echo "== Switched off, it doesn't look"
(cd "$W/files" && sha256sum Chuckhole-Grab-Setup.exe > Chuckhole-Grab-Setup.exe.sha256)
printf 'updates=0\ncolor=3\n' > "$HOME_DIR/settings.txt"; : > "$W/server.log"
"$APP" & sleep 12
[ "$(running)" = 1 ] && ! grep -q GET "$W/server.log" || stop "It looked although that's switched off"
"$APP" --quit; sleep 3

echo "== And now the right one"
printf 'updates=1\ncolor=3\n' > "$HOME_DIR/settings.txt"
"$APP" &
changed() { [ "$(sum "$APP" 2>/dev/null)" != "$WAS" ]; }
until_ 90 changed || stop "It didn't update"
sleep 8
[ "$(sum "$APP")" = "$(sum target/x86_64-pc-windows-msvc/release/ChuckholeGrab.exe)" ] || stop "What's there now isn't the new one"
grep -q "0.0.1 becomes $V" "$HOME_DIR/log.txt" || stop "It wasn't the app that did it"
[ "$(running)" = 1 ] || stop "It isn't running afterwards: $(running)"
[ "$(version)" = "$V" ] || stop "It says it is $(version)"
grep -q "color=3" "$HOME_DIR/settings.txt" || stop "The settings are gone"

echo "== Nothing is left when it's taken off"
touch "$HOME_DIR/closed.txt"
"$(dirname "$APP")/Uninstall.exe" /S
gone() { [ ! -e "$APP" ] && [ ! -e "$HOME_DIR" ]; }
until_ 40 gone || { ls -la "$HOME_DIR"; stop "Something is left"; }
echo "It updates itself to $V"
