#!/bin/zsh
set -euo pipefail
cd "$(dirname "$0")"

swift build -c release
"$(swift build -c release --show-bin-path)/Meantime" --check
python3 Tests/check.py

APP="build/Meantime.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
# A new file moved into place, never a write into the old one: a copy running from this bundle keeps its own file
# (vtool and codesign below also write new files). A rebuild that overwrote it killed a running Meantime.
cp "$(swift build -c release --show-bin-path)/Meantime" "$APP/Contents/MacOS/Meantime.new"
mv -f "$APP/Contents/MacOS/Meantime.new" "$APP/Contents/MacOS/Meantime"
cp Info.plist "$APP/Contents/"
# Sparkle with its symlinks; its XPC services are for sandboxed apps, so they stay out. rsync writes new files too.
rsync -a --delete --exclude XPCServices "$(swift build -c release --show-bin-path)/Sparkle.framework" "$APP/Contents/Frameworks/"
# Compile Liquid Glass layers and the fallback ICNS from the same artwork.
xcrun actool "$PWD/AppIcon.icon" --compile "$PWD/$APP/Contents/Resources" \
  --app-icon AppIcon --platform macosx --minimum-deployment-target 26.0 \
  --output-partial-info-plist "$PWD/build/icon-info.plist" \
  --standalone-icon-behavior all --output-format human-readable-text --warnings
/usr/libexec/PlistBuddy -c 'Merge build/icon-info.plist' "$APP/Contents/Info.plist"
# SwiftPM uses the deployment target as its SDK stamp; AppKit needs the real SDK.
SDK_VERSION=$(xcrun --show-sdk-version)
xcrun vtool -set-build-version macos 26.0 "$SDK_VERSION" -replace \
  -output "$APP/Contents/MacOS/Meantime" "$APP/Contents/MacOS/Meantime"
python3 - "$APP/Contents/MacOS/Meantime" "$SDK_VERSION" <<'PY'
import re
import subprocess
import sys

stamp = subprocess.check_output(["xcrun", "vtool", "-show-build", sys.argv[1]], text=True)
print(stamp, end="")
def version(value):
    return tuple((list(map(int, value.split("."))) + [0, 0])[:3])
minimums = re.findall(r"^\s*minos\s+(\S+)", stamp, re.M)
sdks = re.findall(r"^\s*sdk\s+(\S+)", stamp, re.M)
if not minimums or any(version(v) != (26, 0, 0) for v in minimums):
    sys.exit("The app must target macOS 26.0.")
if not sdks or any(version(v) < version(sys.argv[2]) for v in sdks):
    sys.exit("The app's SDK stamp is older than the installed SDK.")
PY
# Developer ID (hardened runtime + secure timestamp, notarizable) when installed;
# else the stable local identity so TCC survives rebuilds; else ad-hoc.
IDS=$(security find-identity -v -p codesigning 2>/dev/null)
DEV_ID=$(awk '/"Developer ID Application:/{print $2; exit}' <<<"$IDS")
SIGN_ID=$(awk -F'"' '/NotAHotDog Signing/{print $2; exit}' <<<"$IDS")
if [[ -n "${DEV_ID}" ]]; then
  SIGN=(--sign "$DEV_ID" --options runtime --timestamp)
elif [[ -n "${SIGN_ID}" ]]; then
  SIGN=(--sign "$SIGN_ID" --timestamp=none)
else
  echo "No signing identity; falling back to ad-hoc." >&2
  SIGN=(--sign -)
fi
# Sparkle resealed without its XPC services, by the app's own identity (the hardened runtime loads only our team's)
codesign --force "${SIGN[@]}" "$APP/Contents/Frameworks/Sparkle.framework"
codesign --force "${SIGN[@]}" "$APP"
codesign --verify --deep --strict "$APP"
# macOS keys its cached icon to the bundle folder's date, which writes inside it don't change: the Dock kept Stint's.
touch "$APP"
echo "Built: $APP"
