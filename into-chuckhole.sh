#!/bin/sh
# Puts the shared code into Chuckhole: ./into-chuckhole.sh path/to/chuckhole. Its own host.rs stays.
set -e
cd "$(dirname "$0")"
TO=${1:?Say where Chuckhole is}/src-tauri/src/nab
mkdir -p "$TO"
for f in src/nab/*.rs; do [ "$(basename "$f")" = host.rs ] || cp "$f" "$TO/"; done
echo "Copied into $TO"
