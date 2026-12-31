#!/bin/bash
# Makes the moving pictures in media/ out of the app's own drawings: ./clips.sh, in Git Bash. With Rust and ffmpeg.
set -eo pipefail
cd "$(dirname "$0")"
cargo build --locked
APP=$PWD/${CARGO_TARGET_DIR:-target}/debug/ChuckholeGrab.exe
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
mkdir -p media
one() { # its name and its size. With settings of its own, so that yours stay as they are.
  mkdir -p "$D/$1"
  LOCALAPPDATA=$(cygpath -w "$D/$1") "$APP" --film "$1" > "$D/$1.raw"
  ffmpeg -loglevel error -y -f rawvideo -pix_fmt rgba -s "$2" -r 20 -i "$D/$1.raw" -vf "split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" "media/$1.gif"
}
one hero 880x550 & one looks 880x560 &
for j in $(jobs -p); do wait "$j"; done
ls -la media
