#!/bin/sh
# Makes out/Chuckhole-Grab-Setup-<version>.exe. In Git Bash, with Rust, Python and NSIS. It publishes nothing.
set -e
cd "$(dirname "$0")"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MSYS2_ARG_CONV_EXCL='-D'
NSIS=${MAKENSIS:-$LOCALAPPDATA/ChuckholeBuild/nsis-3.11/makensis.exe}
python licences.py
RUSTFLAGS="-C target-feature=+crt-static" cargo build --locked --release --target x86_64-pc-windows-msvc
mkdir -p out
"$NSIS" -V2 -INPUTCHARSET UTF8 -DVERSION="$V" -DBIN="$(cygpath -w target/x86_64-pc-windows-msvc/release)" -DOUT="$(cygpath -w "$PWD/out/Chuckhole-Grab-Setup-$V.exe")" installer.nsi
ls -la out
