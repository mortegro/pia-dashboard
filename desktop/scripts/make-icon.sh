#!/bin/sh
# Renders assets/app-icon.svg into the committed icon files:
#   assets/AppIcon.icns  — bundle icon (CFBundleIconFile) used by scripts/bundle-macos.sh
#   assets/app-icon.png  — 512 px PNG embedded in the binary as the Dock icon for `cargo run`
# Re-run after editing the SVG. Needs rsvg-convert (brew install librsvg) and iconutil (macOS).
set -eu

cd "$(dirname "$0")/.."
svg=assets/app-icon.svg
iconset=$(mktemp -d)/AppIcon.iconset
mkdir -p "$iconset"

for size in 16 32 128 256 512; do
  rsvg-convert -w "$size" -h "$size" "$svg" -o "$iconset/icon_${size}x${size}.png"
  double=$((size * 2))
  rsvg-convert -w "$double" -h "$double" "$svg" -o "$iconset/icon_${size}x${size}@2x.png"
done

iconutil -c icns "$iconset" -o assets/AppIcon.icns
cp "$iconset/icon_512x512.png" assets/app-icon.png
rm -rf "$(dirname "$iconset")"
echo "wrote assets/AppIcon.icns and assets/app-icon.png"
