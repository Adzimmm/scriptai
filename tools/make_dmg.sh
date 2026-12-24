#!/bin/zsh
# Make dist/ScriptAI-<version>.dmg from the app that tools/make_app.sh built.
#   tools/make_dmg.sh [--app target/app/ScriptAI.app] [--out dist]
# Finder is never asked to lay out the window (that needs a permission): python3 writes the .DS_Store.
set -e
ROOT=${0:A:h:h}
cd "$ROOT"
APP=target/app/ScriptAI.app; OUT=dist
while (( $# )); do
  case $1 in --app) APP=$2; shift;; --out) OUT=$2; shift;; *) echo "unknown argument: $1"; exit 2;; esac; shift
done
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
[[ -d $APP ]] || { echo "$APP is missing; run tools/make_app.sh first"; exit 1; }
HAS=$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")
[[ $HAS == $VERSION ]] || { echo "$APP is version $HAS, Cargo.toml says $VERSION; run tools/make_app.sh again"; exit 1; }
codesign --verify --strict "$APP"
VOL=/Volumes/ScriptAI
[[ ! -e $VOL ]] || { echo "$VOL is in use; eject it first"; exit 1; }

T=$(mktemp -d); MNT=; STEP='copying the app'
trap '(( $? == 0 )) || echo "$STEP failed; no DMG was made"; [[ -z $MNT ]] || hdiutil detach -quiet "$MNT" || hdiutil detach -quiet -force "$MNT" || true; rm -rf "$T"' EXIT
mkdir -p $T/root/.background $T/mnt "$OUT"
ditto "$APP" $T/root/ScriptAI.app
ln -s /Applications $T/root/Applications
tiffutil -cathidpicheck tools/brand/dmg.png tools/brand/dmg@2x.png -out $T/root/.background/dmg.tiff 2>/dev/null
STEP='making the disk image'
hdiutil create -quiet -srcfolder $T/root -volname ScriptAI -fs HFS+ -format UDRW $T/rw.dmg
hdiutil attach -quiet -nobrowse -noautoopen $T/rw.dmg; MNT=$VOL
# the window: 640 x 400 of picture, the icons on either side of its arrow
python3 - $VOL .background/dmg.tiff <<'PY'
import os, plistlib, struct, sys
vol, pic = sys.argv[1:]
name, (folder, file) = os.path.basename(vol), pic.split('/')
MAC = 2082844800  # seconds from 1904 to 1970

def alias():  # a version 2 alias record: how Finder finds the picture again
    born = lambda p: int(os.stat(p).st_birthtime) + MAC
    p, d = os.path.join(vol, pic), os.stat(os.path.join(vol, folder)).st_ino
    pas = lambda s, n: bytes([len(s)]) + s.encode().ljust(n - 1, b'\0')
    uni = lambda s: struct.pack('>H', len(s)) + s.encode('utf-16-be')
    b = struct.pack('>h28sI2shI64sII4s4shhI2s10x', 0, pas(name, 28), born(vol), b'H+', 5, d, pas(file, 64),
                    os.stat(p).st_ino, born(p), b'', b'', -1, -1, 0, b'')
    for tag, v in ((0, folder.encode()), (1, struct.pack('>I', d)), (2, f'{name}:{folder}:{file}'.encode()),
                   (14, uni(file)), (15, uni(name)), (18, ('/' + pic).encode()), (19, vol.encode())):
        b += struct.pack('>hH', tag, len(v)) + v + b'\0' * (len(v) % 2)
    b += struct.pack('>hH', -1, 0)
    return struct.pack('>4xHH', len(b) + 8, 2) + b

blob = lambda b: b'blob' + struct.pack('>I', len(b)) + b
plist = lambda **k: blob(plistlib.dumps(k, fmt=plistlib.FMT_BINARY))
spot = lambda x, y: blob(struct.pack('>IIII', x, y, 0xFFFFFFFF, 0xFFFF0000))
records = [  # in Finder's order: by name, then by code
    ('.', b'bwsp', plist(WindowBounds='{{240, 160}, {640, 428}}', ShowSidebar=False, ContainerShowSidebar=False,
                         ShowToolbar=False, ShowStatusBar=False, ShowPathbar=False, ShowTabView=False)),
    ('.', b'icvl', b'typeicnv'),
    ('.', b'icvp', plist(viewOptionsVersion=1, backgroundType=2, backgroundImageAlias=alias(),
                         backgroundColorRed=1.0, backgroundColorGreen=1.0, backgroundColorBlue=1.0,
                         arrangeBy='none', gridOffsetX=0.0, gridOffsetY=0.0, gridSpacing=100.0, iconSize=112.0,
                         textSize=13.0, labelOnBottom=True, showIconPreview=True, showItemInfo=False)),
    ('.', b'vSrn', b'long' + struct.pack('>I', 1)),
    ('Applications', b'Iloc', spot(460, 205)),
    ('ScriptAI.app', b'Iloc', spot(180, 205)),
]
# one leaf in a buddy-allocated file: the header block at 2048, the tree's at 32, the leaf at 4096
leaf = struct.pack('>II', 0, len(records)) + b''.join(
    struct.pack('>I', len(n)) + n.encode('utf-16-be') + code + v for n, code, v in records)
assert len(leaf) <= 4096
head = struct.pack('>258I', 3, 0, 2048 | 11, 32 | 5, 4096 | 12, *[0] * 253)
head += struct.pack('>IB4sI', 1, 4, b'DSDB', 1)
for w in range(32):  # what is free, by power of two
    head += struct.pack('>II', 1, 1 << w) if 6 <= w <= 10 or 13 <= w <= 30 else struct.pack('>I', 0)
out = bytearray(8192)
out[0:32] = struct.pack('>4sIII16x', b'Bud1', 2048, 2048, 2048)
out[32:52] = struct.pack('>5I', 2, 0, len(records), 1, 4096)
out[2048:2048 + len(head)] = head
out[4096:4096 + len(leaf)] = leaf
open(os.path.join(vol, '.DS_Store'), 'wb').write(struct.pack('>I', 1) + out)
PY
rm -rf $VOL/.fseventsd $VOL/.Trashes
sync; hdiutil detach -quiet $VOL; MNT=
DMG=$OUT/ScriptAI-$VERSION.dmg
hdiutil convert -quiet $T/rw.dmg -format ULFO -o $T/ScriptAI.dmg

# look at it the way a person would get it, before it takes the name
STEP='checking the disk image'
hdiutil verify -quiet $T/ScriptAI.dmg
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint $T/mnt $T/ScriptAI.dmg; MNT=$T/mnt
codesign --verify --strict $T/mnt/ScriptAI.app
[[ $(readlink $T/mnt/Applications) == /Applications && -f $T/mnt/.DS_Store && -f $T/mnt/.background/dmg.tiff ]]
diff -r "$APP" $T/mnt/ScriptAI.app
hdiutil detach -quiet $T/mnt; MNT=
mv -f $T/ScriptAI.dmg "$DMG"
ls -la "$DMG"
