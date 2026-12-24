# shot.sh <in.svg|html> <out.png> [w h]
C="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
i=$(cd "$(dirname "$1")" && pwd)/$(basename "$1"); P=$(mktemp -d)
"$C" --headless=new --user-data-dir="$P" --no-first-run --hide-scrollbars --disable-gpu --force-device-scale-factor=1 --force-color-profile=srgb --default-background-color=00000000 --window-size=${3:-1024},${4:-1024} --screenshot="$2" "file://$i" >/dev/null 2>&1
rm -rf "$P"; [ -s "$2" ]
