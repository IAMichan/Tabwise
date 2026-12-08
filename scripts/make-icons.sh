#!/bin/sh
# Makes every icon file from scripts/make-icon.py: the Mac app icon (Sources/App/Assets.xcassets), the Windows app's
# icons (windows/src-tauri/icons) and the README logo (docs/logo.png). Needs Pillow and macOS's iconutil and sips.
set -eu
cd "$(dirname "$0")/.."
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
python3 scripts/make-icon.py "$WORK"
MAC="$WORK/icon-macos-1024.png"
FLAT="$WORK/icon-1024.png"

# Mac: the asset catalog's AppIcon.
SET=Sources/App/Assets.xcassets/AppIcon.appiconset
mkdir -p "$SET"
printf '{\n  "info" : { "author" : "xcode", "version" : 1 }\n}\n' > Sources/App/Assets.xcassets/Contents.json
IMAGES=""
for SIZE in 16 32 128 256 512; do
  for SCALE in 1 2; do
    PX=$((SIZE * SCALE))
    if [ "$SCALE" = 2 ]; then NAME="icon_${SIZE}x${SIZE}@2x.png"; else NAME="icon_${SIZE}x${SIZE}.png"; fi
    sips -z "$PX" "$PX" "$MAC" --out "$SET/$NAME" >/dev/null
    IMAGES="$IMAGES    { \"filename\" : \"$NAME\", \"idiom\" : \"mac\", \"scale\" : \"${SCALE}x\", \"size\" : \"${SIZE}x${SIZE}\" },
"
  done
done
printf '{\n  "images" : [\n%s  ],\n  "info" : { "author" : "xcode", "version" : 1 }\n}\n' "$(printf '%s' "$IMAGES" | sed '$ s/},$/}/')" > "$SET/Contents.json"

# Windows (and the .icns Tauri keeps for other platforms).
ICONS=windows/src-tauri/icons
sips -z 32 32 "$FLAT" --out "$ICONS/32x32.png" >/dev/null
sips -z 128 128 "$FLAT" --out "$ICONS/128x128.png" >/dev/null
sips -z 256 256 "$FLAT" --out "$ICONS/128x128@2x.png" >/dev/null
sips -z 512 512 "$FLAT" --out "$ICONS/icon.png" >/dev/null
python3 - "$FLAT" "$ICONS/icon.ico" <<'PY'
import sys
from PIL import Image
Image.open(sys.argv[1]).save(sys.argv[2], sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
PY
mkdir "$WORK/icon.iconset"
for F in "$SET"/icon_*.png; do cp "$F" "$WORK/icon.iconset/"; done
iconutil -c icns "$WORK/icon.iconset" -o "$ICONS/icon.icns"

# The README.
mkdir -p docs
sips -z 256 256 "$MAC" --out docs/logo.png >/dev/null
echo "Icons written."
