#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

ARCH="$(uname -m)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/Protostellar.app"
DMG_PATH="$DIST_DIR/Protostellar-macos-${ARCH}.dmg"

if [[ "${1:-}" != "--skip-build" ]]; then
    echo "Building Protostellar release binary (${ARCH})..."
    cargo build --release
fi

echo "Assembling ${APP_DIR}..."
rm -rf "$APP_DIR" "$DMG_PATH"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT_DIR/target/release/protostellar" "$APP_DIR/Contents/MacOS/protostellar"
chmod +x "$APP_DIR/Contents/MacOS/protostellar"
cp "$ROOT_DIR/packaging/macos/Info.plist" "$APP_DIR/Contents/Info.plist"
if [[ -f "$ROOT_DIR/packaging/macos/Protostellar.icns" ]]; then
    cp "$ROOT_DIR/packaging/macos/Protostellar.icns" "$APP_DIR/Contents/Resources/Protostellar.icns"
fi
cp -R "$ROOT_DIR/assets" "$APP_DIR/Contents/Resources/assets"

# Ad-hoc sign so macOS Gatekeeper / Apple Silicon allows local execution cleanly.
if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP_DIR" || true
fi

if command -v hdiutil >/dev/null 2>&1; then
    echo "Creating compressed disk image ${DMG_PATH}..."
    STAGING_DIR="$(mktemp -d)"
    cp -R "$APP_DIR" "$STAGING_DIR/"
    ln -s /Applications "$STAGING_DIR/Applications"
    hdiutil create -volname "Protostellar" -srcfolder "$STAGING_DIR" -ov -format UDZO "$DMG_PATH"
    rm -rf "$STAGING_DIR"
    echo "Done! Built:"
    echo "  App bundle: $APP_DIR"
    echo "  Disk image: $DMG_PATH"
else
    echo "Done! Built app bundle: $APP_DIR (hdiutil not available; skipped DMG)"
fi
