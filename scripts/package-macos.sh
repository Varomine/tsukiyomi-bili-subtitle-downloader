#!/usr/bin/env bash
set -euo pipefail

# Build & package TSUKIYOMI.app (+ DMG & ZIP) on macOS.
# Usage:
#   ./scripts/package-macos.sh              # native arch only
#   ./scripts/package-macos.sh --universal  # Apple Silicon (arm64) + Intel (x86_64)

UNIVERSAL=false
if [[ "${1:-}" == "--universal" ]]; then
  UNIVERSAL=true
fi

APP_NAME="TSUKIYOMI"
VERSION="$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
DIST_DIR="dist"
APP_BUNDLE="${DIST_DIR}/${APP_NAME}.app"

rm -rf "${DIST_DIR}"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

if [[ "${UNIVERSAL}" == "true" ]]; then
  echo "Building macOS Universal binary (arm64 + x86_64)..."
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  lipo -create \
    target/aarch64-apple-darwin/release/tsukiyomi \
    target/x86_64-apple-darwin/release/tsukiyomi \
    -output "${APP_BUNDLE}/Contents/MacOS/tsukiyomi"
  ARCH_LABEL="universal"
else
  echo "Building macOS native binary..."
  cargo build --release
  cp target/release/tsukiyomi "${APP_BUNDLE}/Contents/MacOS/tsukiyomi"
  ARCH_LABEL="$(uname -m)"
fi

chmod +x "${APP_BUNDLE}/Contents/MacOS/tsukiyomi"

# Generate AppIcon.icns
ICONSET_DIR="${DIST_DIR}/AppIcon.iconset"
python3 scripts/gen_macos_icon.py "${ICONSET_DIR}"
iconutil -c icns "${ICONSET_DIR}" -o "${APP_BUNDLE}/Contents/Resources/AppIcon.icns"
rm -rf "${ICONSET_DIR}"

# Write Info.plist
cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>dev.tsukiyomi.app</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>tsukiyomi</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

# Ad-hoc sign bundle so macOS accepts local launch cleanly
codesign --force --deep --sign - "${APP_BUNDLE}"

# Create ZIP archive
ZIP_OUT="${DIST_DIR}/${APP_NAME}-macOS-${ARCH_LABEL}.zip"
ditto -c -k --sequesterRsrc --keepParent "${APP_BUNDLE}" "${ZIP_OUT}"

# Create drag-to-Applications DMG
DMG_STAGING="${DIST_DIR}/dmg-staging"
DMG_OUT="${DIST_DIR}/${APP_NAME}-macOS-${ARCH_LABEL}.dmg"
mkdir -p "${DMG_STAGING}"
cp -R "${APP_BUNDLE}" "${DMG_STAGING}/"
ln -s /Applications "${DMG_STAGING}/Applications"
hdiutil create -volname "${APP_NAME}" -srcfolder "${DMG_STAGING}" -ov -format UDZO "${DMG_OUT}"
rm -rf "${DMG_STAGING}"

echo "Done:"
ls -lh "${ZIP_OUT}" "${DMG_OUT}"
