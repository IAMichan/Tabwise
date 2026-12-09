#!/bin/sh
# Makes every icon file from scripts/make-icon.py: the Mac app icon (Sources/App/AppIcon.icon, light and dark), the
# Windows app's icons (windows/src-tauri/icons), the native Windows and Linux app's (native/app/assets) and the README
# logos (docs/logo.png, docs/logo-dark.png). Needs Pillow and macOS's iconutil and sips.
set -eu
cd "$(dirname "$0")/.."
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
python3 scripts/make-icon.py "$WORK"
MAC="$WORK/icon-macos-1024.png"
FLAT="$WORK/icon-1024.png"

# Mac: an Icon Composer icon, which macOS 26 draws in its own shape, light or dark, and from which Xcode makes the
# .icns for older macOS. The background is the fill, the mark the one layer. The colors are TabwiseTheme.Brand's.
ICON=Sources/App/AppIcon.icon
rm -rf "$ICON" Sources/App/Assets.xcassets/AppIcon.appiconset
mkdir -p "$ICON/Assets"
cp "$WORK/mark-1024.png" "$ICON/Assets/mark.png"
cp "$WORK/mark-dark-1024.png" "$ICON/Assets/mark-dark.png"
cat > "$ICON/icon.json" <<'JSON'
{
  "fill-specializations" : [
    {
      "value" : {
        "linear-gradient" : [
          "srgb:0.98039,0.96863,0.94118,1.00000",
          "srgb:0.91765,0.89412,0.84314,1.00000"
        ]
      }
    },
    {
      "appearance" : "dark",
      "value" : {
        "linear-gradient" : [
          "srgb:0.18039,0.16863,0.15686,1.00000",
          "srgb:0.08235,0.07843,0.07059,1.00000"
        ]
      }
    }
  ],
  "groups" : [
    {
      "layers" : [
        {
          "image-name-specializations" : [
            { "value" : "mark.png" },
            { "appearance" : "dark", "value" : "mark-dark.png" }
          ],
          "name" : "mark"
        }
      ],
      "shadow" : { "kind" : "none", "opacity" : 0 },
      "translucency" : { "enabled" : false, "value" : 0 }
    }
  ],
  "supported-platforms" : { "squares" : [ "macOS" ] }
}
JSON

# Windows (and the .icns Tauri keeps for other platforms).
ICONS=windows/src-tauri/icons
sips -z 32 32 "$FLAT" --out "$ICONS/32x32.png" >/dev/null
sips -z 128 128 "$FLAT" --out "$ICONS/128x128.png" >/dev/null
sips -z 256 256 "$FLAT" --out "$ICONS/128x128@2x.png" >/dev/null
sips -z 512 512 "$FLAT" --out "$ICONS/icon.png" >/dev/null
python3 - "$FLAT" "$ICONS/icon.ico" native/app/assets/tabwise.ico <<'PY'
import sys
from PIL import Image
for out in sys.argv[2:]:
    Image.open(sys.argv[1]).save(out, sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
PY
mkdir "$WORK/icon.iconset"
for SIZE in 16 32 128 256 512; do
  sips -z "$SIZE" "$SIZE" "$MAC" --out "$WORK/icon.iconset/icon_${SIZE}x${SIZE}.png" >/dev/null
  sips -z $((SIZE * 2)) $((SIZE * 2)) "$MAC" --out "$WORK/icon.iconset/icon_${SIZE}x${SIZE}@2x.png" >/dev/null
done
iconutil -c icns "$WORK/icon.iconset" -o "$ICONS/icon.icns"

# The native Windows and Linux app's tray icon.
sips -z 64 64 "$FLAT" --out native/app/assets/icon64.png >/dev/null

# The README, light and dark.
mkdir -p docs
sips -z 256 256 "$MAC" --out docs/logo.png >/dev/null
sips -z 256 256 "$WORK/icon-macos-dark-1024.png" --out docs/logo-dark.png >/dev/null
echo "Icons written."
