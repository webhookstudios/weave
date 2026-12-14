#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
APP="target/macos/Weave.app"
OUT="$ROOT/dist/Weave-${VERSION}-macos-universal.dmg"
mkdir -p target/macos dist

cargo build --release -p weave --target aarch64-apple-darwin
cargo build --release -p weave --target x86_64-apple-darwin

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

lipo -create \
  target/aarch64-apple-darwin/release/weave \
  target/x86_64-apple-darwin/release/weave \
  -output "$APP/Contents/MacOS/weave"
chmod +x "$APP/Contents/MacOS/weave"

ICONSET="target/macos/Weave.iconset"
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
cp packaging/icons/32x32.png "$ICONSET/icon_16x16@2x.png"
cp packaging/icons/32x32.png "$ICONSET/icon_32x32.png"
cp packaging/icons/64x64.png "$ICONSET/icon_32x32@2x.png"
cp packaging/icons/128x128.png "$ICONSET/icon_128x128.png"
cp packaging/icons/256x256.png "$ICONSET/icon_128x128@2x.png"
cp packaging/icons/256x256.png "$ICONSET/icon_256x256.png"
cp packaging/icons/512x512.png "$ICONSET/icon_256x256@2x.png"
cp packaging/icons/512x512.png "$ICONSET/icon_512x512.png"
cp packaging/icons/1024x1024.png "$ICONSET/icon_512x512@2x.png"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Weave.icns"

cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>weave</string>
  <key>CFBundleIconFile</key><string>Weave</string>
  <key>CFBundleIdentifier</key><string>io.github.webhookstudios.Weave</string>
  <key>CFBundleName</key><string>Weave</string>
  <key>CFBundleDisplayName</key><string>Weave</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>PDF Document</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>CFBundleTypeExtensions</key><array><string>pdf</string></array>
    </dict>
  </array>
</dict>
</plist>
EOF

rm -rf target/macos/dmg
mkdir -p target/macos/dmg
cp -R "$APP" target/macos/dmg/
ln -s /Applications target/macos/dmg/Applications

rm -f "$OUT"
hdiutil create -volname "Weave" -srcfolder target/macos/dmg -ov -format UDZO "$OUT"
echo "Created $OUT"
