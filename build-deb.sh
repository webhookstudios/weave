#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
ARCH="$(dpkg --print-architecture)"
STAGE="$ROOT/target/deb/weave_${VERSION}_${ARCH}"
OUT_DIR="$ROOT/dist"
OUT="$OUT_DIR/weave_${VERSION}_${ARCH}.deb"

echo "Building Weave ${VERSION} (${ARCH})..."
cargo build --release -p weave

rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/doc/weave" \
  "$STAGE/usr/share/icons/hicolor/scalable/apps"

install -m 0755 target/release/weave "$STAGE/usr/bin/weave"
install -m 0644 packaging/linux/io.github.webhookstudios.Weave.desktop \
  "$STAGE/usr/share/applications/io.github.webhookstudios.Weave.desktop"
install -m 0644 packaging/linux/io.github.webhookstudios.Weave.svg \
  "$STAGE/usr/share/icons/hicolor/scalable/apps/io.github.webhookstudios.Weave.svg"

for size in 32 64 128 256 512; do
  if [ -f "packaging/icons/${size}x${size}.png" ]; then
    install -d "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps"
    install -m 0644 "packaging/icons/${size}x${size}.png" \
      "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/io.github.webhookstudios.Weave.png"
  fi
done

install -m 0644 NOTICE "$STAGE/usr/share/doc/weave/NOTICE"
install -m 0644 LICENSE-MIT "$STAGE/usr/share/doc/weave/LICENSE-MIT"
install -m 0644 LICENSE-APACHE "$STAGE/usr/share/doc/weave/LICENSE-APACHE"

cat >"$STAGE/DEBIAN/control" <<EOF
Package: weave
Version: $VERSION
Section: office
Priority: optional
Architecture: $ARCH
Maintainer: Webhook Studios <hello@webhookstudios.com>
Depends: libc6, libgcc-s1, libstdc++6, libgl1, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libfontconfig1, libdbus-1-3, zlib1g
Recommends: xdg-desktop-portal
Homepage: https://github.com/webhookstudios/weave
Description: Sedge PDF workbench for reading, editing, OCR, signing, and accessibility
 Weave is a cross-platform PDF workbench in the Sedge suite with multi-tab
 viewing, page organizing, merge and split, OCR, text and image editing,
 QuickSign and digital signatures, redaction, and an accessibility suite.
EOF

cat >"$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"
cp "$STAGE/DEBIAN/postinst" "$STAGE/DEBIAN/postrm"

mkdir -p "$OUT_DIR"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
echo "Created $OUT"
