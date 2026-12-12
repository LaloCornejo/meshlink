#!/bin/zsh
# Build a Release app and wrap it in a drag-to-Applications DMG.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

IDENTITY="${MESHLINK_SIGN_IDENTITY:-meshlink-local}"
if ! security find-identity -v -p codesigning | grep -q "\"$IDENTITY\""; then
  echo "signing identity '$IDENTITY' not found" >&2
  echo "create it with the steps in docs/mac-signing.md" >&2
  exit 1
fi

if [ ! -d MeshlinkMac.xcodeproj ]; then
  xcodegen generate
fi

xcodebuild -project MeshlinkMac.xcodeproj -scheme MeshlinkMac \
  -configuration Release -destination 'platform=macOS' \
  CODE_SIGN_IDENTITY="$IDENTITY" build

APP=$(xcodebuild -project MeshlinkMac.xcodeproj -scheme MeshlinkMac \
  -configuration Release -showBuildSettings 2>/dev/null |
  awk -F' = ' '/ TARGET_BUILD_DIR /{dir=$2} / FULL_PRODUCT_NAME /{name=$2} END{print dir "/" name}')

if [ ! -d "$APP" ]; then
  echo "release app not found" >&2
  exit 1
fi

codesign --verify --deep --strict "$APP"
VERSION=$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$APP/Contents/Info.plist")
OUT="$ROOT/dist"
mkdir -p "$OUT"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

ditto "$APP" "$STAGE/meshlink.app"
xattr -cr "$STAGE/meshlink.app"
ln -s /Applications "$STAGE/Applications"

DMG="$OUT/meshlink-$VERSION.dmg"
rm -f "$DMG"
hdiutil create -volname "meshlink $VERSION" -srcfolder "$STAGE" \
  -ov -format UDZO "$DMG" >/dev/null
hdiutil verify "$DMG" >/dev/null

echo "$DMG"
ls -lh "$DMG"
