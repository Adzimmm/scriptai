#!/bin/zsh
# Build ScriptAI.app and install it.
#   tools/make_app.sh [--skip-build] [--dest /Applications]
# Signed ad hoc: for this Mac only. Low parallelism, for an 8 GB Mac.
set -e
ROOT=${0:A:h:h}
SKIP=0; DEST=/Applications
while (( $# )); do
  case $1 in --skip-build) SKIP=1;; --dest) DEST=$2; shift;; *) echo "unknown argument: $1"; exit 2;; esac; shift
done
cd "$ROOT"
# no folder names of the computer it was built on inside the program
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry/src=crates --remap-path-prefix=$HOME=/build"
(( SKIP )) || CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3} cargo build --release -p scriptai
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
BUILD=$(git rev-list --count HEAD)
WORK=$ROOT/target/app; APP=$WORK/ScriptAI.app
rm -rf "$WORK"; mkdir -p "$APP"/Contents/{MacOS,Resources}
cp target/release/scriptai "$APP/Contents/MacOS/ScriptAI"
cp tools/brand/{ScriptAI,document}.icns "$APP/Contents/Resources/"
mkdir -p "$APP/Contents/Resources/agent"
cp ../adzim-agent/brain/{kraf_otak.py,agent_jobs.py,SCRIPTAI.md} "$APP/Contents/Resources/agent/"
cp NOTICE assets/fonts/OFL-*.txt "$APP/Contents/Resources/"
sed -e "s/@VERSION@/$VERSION/" -e "s/@BUILD@/$BUILD/" tools/Info.plist.in > "$APP/Contents/Info.plist"
plutil -lint -s "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
xattr -cr "$APP"
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
# only ever replace our own app
if [[ -d $DEST/ScriptAI.app ]]; then
  ID=$(defaults read "$DEST/ScriptAI.app/Contents/Info" CFBundleIdentifier 2>/dev/null || true)
  [[ $ID == com.scriptai.app || $ID == my.*.scriptai ]] || { echo "$DEST/ScriptAI.app is another app; not replaced"; exit 1; }
  rm -rf "$DEST/ScriptAI.app"
fi
ditto "$APP" "$DEST/ScriptAI.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/ScriptAI.app"
echo "Installed $DEST/ScriptAI.app ($VERSION, build $BUILD)"
