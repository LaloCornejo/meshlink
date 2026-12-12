#!/bin/zsh
# Build the Mac app, sign it with the local identity if present, and install it.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

CONFIG="${1:-Debug}"
IDENTITY="${MESHLINK_SIGN_IDENTITY:-meshlink-local}"
if [ "$IDENTITY" != "-" ] && ! security find-identity -v -p codesigning | grep -q "\"$IDENTITY\""; then
  echo "warning: signing identity '$IDENTITY' not found; building ad-hoc"
  echo "warning: TCC grants reset on every rebuild with an ad-hoc signature"
  IDENTITY="-"
fi

if [ ! -d MeshlinkMac.xcodeproj ]; then
  echo "generating MeshlinkMac.xcodeproj"
  xcodegen generate
fi

xcodebuild -project MeshlinkMac.xcodeproj -scheme MeshlinkMac \
  -configuration "$CONFIG" -destination 'platform=macOS' \
  CODE_SIGN_IDENTITY="$IDENTITY" build

APP=$(xcodebuild -project MeshlinkMac.xcodeproj -scheme MeshlinkMac \
  -configuration "$CONFIG" -showBuildSettings 2>/dev/null |
  awk -F' = ' '/ TARGET_BUILD_DIR /{dir=$2} / FULL_PRODUCT_NAME /{name=$2} END{print dir "/" name}')

if [ ! -d "$APP" ]; then
  echo "built app not found" >&2
  exit 1
fi

pkill -f "meshlink.app/Contents/MacOS/meshlink" 2>/dev/null || true
sleep 1
rm -rf /Applications/meshlink.app
ditto "$APP" /Applications/meshlink.app
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
  -f /Applications/meshlink.app
open /Applications/meshlink.app

echo "installed /Applications/meshlink.app"
codesign -d -r- /Applications/meshlink.app 2>&1 | grep designated || true
