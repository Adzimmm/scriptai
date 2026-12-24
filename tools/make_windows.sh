#!/bin/zsh
# Build ScriptAI for Windows (x64) on a Mac: dist/ScriptAI-Setup-<version>.exe and a zip.
# Needs: zig, makensis (brew install zig makensis) and rustup target add x86_64-pc-windows-gnullvm
set -e
cd ${0:A:h:h}
T=x86_64-pc-windows-gnullvm
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
W=$PWD/target/windows; mkdir -p $W dist/app
sed "s/@VERSION@/$VERSION/g; s/@COMMAS@/${VERSION//./,},0/g; s#@ICON@#$PWD/tools/brand/ScriptAI.ico#" tools/windows.rc.in > $W/app.rc
zig rc /fo $W/app.res $W/app.rc
zig cc -target x86_64-windows-gnu -O1 -fno-builtin -c tools/zig-math.c -o $W/math.o
export SCRIPTAI_RES=$W/app.res SCRIPTAI_MATH=$W/math.o
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=$PWD/tools/zig-link.sh
# no folder names of the computer it was built on inside the program
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry/src=crates --remap-path-prefix=$HOME=/build"
CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3} cargo build --release --locked -p scriptai --target $T
cp target/$T/release/scriptai.exe dist/app/ScriptAI.exe
mkdir -p dist/app/agent
cp ../adzim-agent/brain/{kraf_otak.py,agent_jobs.py,SCRIPTAI.md} dist/app/agent/
# without a language set, makensis stops with bad_alloc on a Mac
LC_ALL=en_US.UTF-8 makensis -V2 -DVERSION=$VERSION tools/windows.nsi
rm -f dist/ScriptAI-$VERSION-windows-x64.zip
cp NOTICE dist/app/NOTICE.txt
(cd dist/app && zip -qr ../ScriptAI-$VERSION-windows-x64.zip .)
ls -la dist
