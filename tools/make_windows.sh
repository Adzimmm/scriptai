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
rm -rf dist/app/agent; tools/agent_files.sh dist/app
cp NOTICE dist/app/NOTICE.txt
# uv gets Python for the Agent's brain the first time it is used; this version and no other
UV=0.14.0; UV_SUM=4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f
UVZIP=$W/uv-$UV/uv.zip
if [[ ! -f $UVZIP ]]; then
  mkdir -p ${UVZIP:h}
  curl -fsSL -o $UVZIP.part https://github.com/astral-sh/uv/releases/download/$UV/uv-x86_64-pc-windows-msvc.zip
  mv $UVZIP.part $UVZIP
fi
echo "$UV_SUM  $UVZIP" | shasum -a 256 -c -
mkdir -p dist/app/tools
unzip -oqj $UVZIP uv.exe -d dist/app/tools
# without a language set, makensis stops with bad_alloc on a Mac
LC_ALL=en_US.UTF-8 makensis -V2 -DVERSION=$VERSION tools/windows.nsi
rm -f dist/ScriptAI-$VERSION-windows-x64.zip
(cd dist/app && zip -qr ../ScriptAI-$VERSION-windows-x64.zip .)
# for AI Suite, whose apps share one tools folder; and its picture there
rm -rf dist/suite; mkdir -p dist/suite
COMMIT=$(git rev-parse --short=8 HEAD)
(cd dist/app && zip -qr ../suite/ScriptAI-$COMMIT.zip . -x 'tools/*')
PIC=dist/app/adzim/icon.png
cp $PIC dist/suite/ScriptAI-icon-$(shasum -a 256 $PIC | cut -c1-8).png
ls -la dist dist/suite
