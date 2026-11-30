#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
: "${MACOSX_DEPLOYMENT_TARGET:=14.0}"
export MACOSX_DEPLOYMENT_TARGET
cargo build --release --locked
app="dist/Messenger.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/messenger-desktop "$app/Contents/MacOS/"
cp resources/Info.plist "$app/Contents/"
cp resources/icon.icns "$app/Contents/Resources/"
plutil -lint "$app/Contents/Info.plist"
echo "Unsigned app prepared at $app. Signing/notarization is a separate release step."
