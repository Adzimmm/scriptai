#!/bin/zsh
# Rebuilds every PNG, iconset and icns in this folder from the SVGs. Needs Google Chrome and the Xcode command line tools.
#   ./render.sh          from the SVGs as they are
#   ./render.sh --draw   first redraw the SVGs from src/*.py (this overwrites hand edits to them)
set -e
cd "$(dirname "$0")"
PICK=final-A            # the icon that becomes ScriptAI.icns
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
swiftc -O src/shrink.swift -o $T/shrink
if [[ "$1" == --draw ]]; then
  swiftc -O src/glyphs.swift -o $T/glyphs
  mkdir -p candidates
  GLYPHS=$T/glyphs python3 -B src/candidates.py candidates
  GLYPHS=$T/glyphs python3 -B src/finals.py .
fi
one() { # <svg> <name> : 1024 from the full drawing, 32 and 16 from small/ when they exist
  zsh src/shot.sh $1 $T/$2-1024.png
  for z in 512 256 128 64 32 16; do
    if [[ -f small/$2-$z.svg ]]; then zsh src/shot.sh small/$2-$z.svg $T/s.png; $T/shrink $T/s.png $z $T/$2-$z.png
    else $T/shrink $T/$2-1024.png $z $T/$2-$z.png; fi
  done
}
icns() { # <name> <iconset> <icns>
  mkdir -p $2
  for z in 16 32 128 256 512; do
    cp $T/$1-$z.png $2/icon_${z}x${z}.png
    cp $T/$1-$((z*2)).png $2/icon_${z}x${z}@2x.png
  done
  iconutil -c icns $2 -o $3
}
for i in 1 2 3 4 5; do one candidates/candidate-$i.svg candidate-$i; done
for n in final-A final-B document; do one $n.svg $n; done
cp $T/final-A-1024.png final-A.png; cp $T/final-B-1024.png final-B.png
icns $PICK ScriptAI.iconset ScriptAI.icns
icns document $T/document.iconset document.icns
size=($(python3 -B src/sheet.py $T $T/c.html 1:candidate-1 2:candidate-2 3:candidate-3 4:candidate-4 5:candidate-5))
zsh src/shot.sh $T/c.html candidates.png $size
size=($(python3 -B src/sheet.py $T $T/f.html A:final-A B:final-B))
zsh src/shot.sh $T/f.html finals.png $size
