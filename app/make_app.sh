#!/usr/bin/env bash
# Builds the UI and the app, and wraps the binary in a macOS .app bundle (target/Dabao SHRINCS Signer.app).
set -euo pipefail
cd "$(dirname "$0")"
(cd ui && npm run build >/dev/null)
cargo build --release
A="target/Dabao SHRINCS Signer.app"
mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp target/release/dabao-shrincs-signer "$A/Contents/MacOS/dabao-shrincs-signer"
if [ ! -f "$A/Contents/Resources/AppIcon.icns" ]; then
  T=$(mktemp -d); mkdir -p "$T/AppIcon.iconset"
  for s in 16 32 128 256 512; do
    sips -z $s $s icons/icon.png --out "$T/AppIcon.iconset/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) icons/icon.png --out "$T/AppIcon.iconset/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$T/AppIcon.iconset" -o "$A/Contents/Resources/AppIcon.icns"
fi
cat > "$A/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Dabao SHRINCS Signer</string>
  <key>CFBundleDisplayName</key><string>Dabao SHRINCS Signer</string>
  <key>CFBundleIdentifier</key><string>io.github.dabao-shrincs-signer</string>
  <key>CFBundleExecutable</key><string>dabao-shrincs-signer</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
</dict></plist>
PLIST
codesign --force --deep -s - "$A" >/dev/null 2>&1 || true
echo "built: $A"
